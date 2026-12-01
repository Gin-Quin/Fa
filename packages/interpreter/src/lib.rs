//! The compile-time interpreter of Fa (advanced brief §12.6).
//!
//! It runs analyzed code while compiling: `static` values, `@` calls, `@if`
//! conditions and `@for` iterables, `@test` blocks and computed
//! configuration files. It does not run programs: `fa run` compiles to Bun
//! (advanced brief D6).
//!
//! The crate knows nothing of the analyzer: the analyzer *lowers* the checked
//! tree into the [`ir`] (every name resolved, every call bound, every
//! arithmetic operation carrying the range of its result under the target,
//! decision D49) and asks the [`Interpreter`] to evaluate it, answering its
//! questions through the [`Host`] trait (the lowered function of a key, the
//! value of a module-level value). So `fa-analyzer` depends on this crate,
//! and the [`Value`]s it computes are what the backends embed as constants.
//!
//! - Values are copied on write ([`value`]); evaluation is deterministic:
//!   there is no clock, randomness, environment or I/O here. The analyzer
//!   reads the build inputs (`@readFile`, `@readDirectory`) and gives the
//!   results as values.
//! - Bounds: 100 million evaluated expressions per evaluation (D26), a depth
//!   of nested calls ([`Limits`]).
//! - Code with an outside effect is lowered to [`ir::Expr::Impure`]: the
//!   analyzer rejects a callee that can reach it (`META002`) before running
//!   it.

// The boundary of the engines (design/resolved-forms.md §5.1): no raw read of the analysis
// outside a function marked `#[expect(deprecated, reason = "raw: <family>")]`, and no stale mark.
#![deny(deprecated, unfulfilled_lint_expectations)]

pub mod builtins;
mod callbacks;
pub mod eval;
pub mod ir;
pub mod json;
mod machine;
pub mod memory;
pub mod references;
mod strings;
pub mod text;
pub mod types;
pub mod value;

pub use eval::{Error, Host, Interpreter, Limits};
pub use value::Value;

/// The stack of an evaluation thread, for lowering and host operations.
/// Fa expressions and calls use heap continuations independently of it.
/// Only the pages touched are committed.
pub const STACK_SIZE: usize = 64 << 20;

std::thread_local! {
	/// Whether this thread is an evaluation thread (a nested evaluation
	/// runs in place).
	static ON_LARGE_STACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The smallest stack an evaluation thread falls back to.
const MINIMUM_STACK_SIZE: usize = 16 << 20;

/// The stack an evaluation thread is given at least, when the address
/// space is limited and shared by several of them.
const SHARED_STACK_SIZE: usize = STACK_SIZE;

/// An evaluation to run, its lifetime erased ([`on_large_stack`] waits for
/// it to finish).
type Job = Box<dyn FnOnce() + Send + 'static>;

/// The evaluation threads (design/parallel-pipeline.md, P8): started on
/// demand, up to one per core, then reused, so that the analyses running
/// in parallel (`fa_analyzer::pipeline`) evaluate in parallel too, and no
/// evaluation pays for a thread.
struct Pool {
	state: std::sync::Mutex<PoolState>,
	/// Signaled when an evaluation is queued.
	queued: std::sync::Condvar,
}

struct PoolState {
	jobs: std::collections::VecDeque<Job>,
	/// The threads started.
	threads: usize,
	/// The threads waiting for an evaluation.
	idle: usize,
	/// The most threads: one per core, fewer when the address space is
	/// limited (they share a quarter of it), or when one couldn't start.
	most: usize,
	/// The stack of every thread (the first thread may lower it, when such
	/// a stack can't be reserved).
	stack: usize,
}

impl Pool {
	fn get() -> &'static Pool {
		static POOL: std::sync::OnceLock<Pool> = std::sync::OnceLock::new();
		POOL.get_or_init(|| {
			let cores = std::thread::available_parallelism().map_or(1, usize::from);
			let (most, stack) = match memory::address_space_limit() {
				None => (cores, STACK_SIZE),
				// the stacks take a quarter of the address space, together
				Some(limit) => {
					let budget = limit / 4;
					let most = (budget / SHARED_STACK_SIZE).clamp(1, cores);
					(most, (budget / most).clamp(MINIMUM_STACK_SIZE, STACK_SIZE))
				}
			};
			Pool {
				state: std::sync::Mutex::new(PoolState {
					jobs: std::collections::VecDeque::new(),
					threads: 0,
					idle: 0,
					most,
					stack,
				}),
				queued: std::sync::Condvar::new(),
			}
		})
	}

	fn lock(&self) -> std::sync::MutexGuard<'_, PoolState> {
		self.state
			.lock()
			.unwrap_or_else(|poisoned| poisoned.into_inner())
	}

	/// Queues an evaluation, and starts a thread for it when every thread
	/// is busy and there may be one more.
	fn submit(&'static self, job: Job) {
		let mut state = self.lock();
		state.jobs.push_back(job);
		if state.jobs.len() > state.idle && state.threads < state.most {
			self.start(&mut state);
		}
		drop(state);
		self.queued.notify_one();
	}

	/// Starts a thread (the pool's lock held). The first thread lowers the
	/// stack of all of them until one can be reserved; when a later one
	/// can't start, the pool keeps the threads it has.
	fn start(&'static self, state: &mut PoolState) {
		loop {
			let stack = state.stack;
			let started = std::thread::Builder::new()
				.name("fa-interpreter".into())
				.stack_size(stack)
				.spawn(move || self.work());
			match started {
				Ok(_) => {
					state.threads += 1;
					return;
				}
				Err(_) if state.threads == 0 && stack > MINIMUM_STACK_SIZE => {
					state.stack = (stack / 4).max(MINIMUM_STACK_SIZE);
				}
				Err(error) if state.threads == 0 => {
					panic!("the evaluation thread can't be started: {error}")
				}
				Err(_) => {
					state.most = state.threads;
					return;
				}
			}
		}
	}

	/// The loop of an evaluation thread: runs the evaluations queued.
	fn work(&self) {
		ON_LARGE_STACK.set(true);
		let mut state = self.lock();
		loop {
			match state.jobs.pop_front() {
				Some(job) => {
					drop(state);
					job();
					state = self.lock();
				}
				None => {
					state.idle += 1;
					state = self
						.queued
						.wait(state)
						.unwrap_or_else(|poisoned| poisoned.into_inner());
					state.idle -= 1;
				}
			}
		}
	}
}

/// Runs `f` on an evaluation thread, whose stack is [`STACK_SIZE`] for
/// lowering and host operations. Fa call depth uses the explicit stack and
/// [`Limits::depth`]. A panic of `f` is resumed in the caller.
///
/// The evaluation threads are a pool, started on demand up to one per
/// core and reused: evaluations of parallel analyses run in parallel. When
/// the address space is limited (`ulimit -v`), the threads share a quarter
/// of it (fewer threads, smaller stacks), or when such a stack can't be
/// reserved, a smaller one is used. Neither case lowers the Fa call limit.
/// Called from an evaluation thread, `f` runs in place.
pub fn on_large_stack<R: Send>(f: impl FnOnce() -> R + Send) -> R {
	if ON_LARGE_STACK.get() {
		return f();
	}
	let (sender, receiver) = std::sync::mpsc::sync_channel(1);
	let job = move || {
		let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
		let _ = sender.send(result);
	};
	let job: Box<dyn FnOnce() + Send + '_> = Box::new(job);
	// SAFETY: the job borrows from this frame (`f` and its result); this
	// function returns only once the job sent its result, after which it
	// touches nothing borrowed (`f` was consumed; the channel is shared
	// and outlives both ends). The receive below can't fail before then:
	// the job catches the panics of `f`, and a thread never drops a job
	// without running it.
	let job: Job = unsafe { std::mem::transmute::<Box<dyn FnOnce() + Send + '_>, Job>(job) };
	Pool::get().submit(job);
	match receiver.recv() {
		Ok(Ok(result)) => result,
		Ok(Err(panic)) => std::panic::resume_unwind(panic),
		Err(_) => unreachable!("an evaluation thread sends its result"),
	}
}

#[cfg(test)]
mod tests {
	use std::sync::Arc;

	use ethnum::I256;
	use rustc_hash_free::Functions;

	use super::*;
	use crate::ir::{
		Arg, ArithOp, CompareOp, Expr, FnKey, Function, Item, Node, Num, Param, Part, Place, Step,
	};

	/// A host over a table of functions (no globals).
	mod rustc_hash_free {
		use std::collections::HashMap;
		use std::sync::Arc;

		use crate::ir::{FnKey, Function, GlobalKey};
		use crate::{Error, Host, Value};

		#[derive(Default)]
		pub struct Functions(pub HashMap<FnKey, Arc<Function>>);

		impl Host for Functions {
			fn function(&mut self, key: FnKey) -> Result<Arc<Function>, Error> {
				self.0
					.get(&key)
					.cloned()
					.ok_or_else(|| Error::Unsupported("an unknown function".into()))
			}

			fn global(&mut self, _key: GlobalKey) -> Result<Value, Error> {
				Err(Error::Unsupported("globals".into()))
			}
		}
	}

	const INTEGER: Num = Num::Int {
		min: I256::from_words(-1, -(1i128 << 63)),
		max: I256::from_words(0, (1i128 << 63) - 1),
	};

	fn js_integer() -> Num {
		let max = I256::from((1i64 << 53) - 1);
		Num::Int { min: -max, max }
	}

	fn int(value: i64) -> Expr {
		Expr::Const(Value::int(value))
	}

	fn local(slot: u32) -> Node {
		node(Expr::Local(slot))
	}

	std::thread_local! {
		/// The expressions of the function being built, children first.
		static NODES: std::cell::RefCell<Vec<Expr>> = const { std::cell::RefCell::new(Vec::new()) };
	}

	/// Adds an expression to the function being built: its index.
	fn node(expr: Expr) -> Node {
		NODES.with(|nodes| {
			let mut nodes = nodes.borrow_mut();
			nodes.push(expr);
			nodes.len() - 1
		})
	}

	fn nodes(exprs: Vec<Expr>) -> Vec<Node> {
		exprs.into_iter().map(node).collect()
	}

	/// The expressions of the function built so far.
	fn take_nodes() -> Vec<Expr> {
		NODES.with(std::cell::RefCell::take)
	}

	/// The expressions built so far, `expr` last.
	fn code(expr: Expr, slots: u32) -> Arc<Function> {
		let body = node(expr);
		Arc::new(Function {
			slots,
			nodes: take_nodes(),
			body,
			..Function::default()
		})
	}

	fn run(host: &mut Functions, expr: Expr, slots: u32) -> Result<Value, Error> {
		Interpreter::new(host, Limits::default()).evaluate(code(expr, slots))
	}

	/// `function add = (x, y) => x + y`.
	fn add() -> Function {
		Function {
			name: "add".into(),
			params: vec![
				Param {
					slot: 0,
					default: None,
				},
				Param {
					slot: 1,
					default: Some(node(int(10))),
				},
			],
			captures: Vec::new(),
			slots: 2,
			body: node(Expr::Arith(ArithOp::Add, INTEGER, local(0), local(1))),
			nodes: take_nodes(),
		}
	}

	#[test]
	fn borrowed_arguments_preserve_mutations_on_return_and_error() {
		for fails in [false, true] {
			let mut host = Functions::default();
			let place = crate::ir::Place {
				slot: 0,
				steps: vec![],
			};
			let body = Expr::Block(nodes(vec![
				Expr::Mutate("Array#push", place.clone(), nodes(vec![int(9)])),
				if fails {
					Expr::Throw(node(int(4)))
				} else {
					Expr::none()
				},
			]));
			host.0.insert(
				FnKey(0, 80),
				Arc::new(Function {
					name: "append".into(),
					params: vec![Param {
						slot: 0,
						default: None,
					}],
					captures: vec![],
					slots: 1,
					body: node(body),
					nodes: take_nodes(),
				}),
			);
			let call = Expr::CallFunction(
				FnKey(0, 80),
				vec![Arg::Value(node(Expr::Borrow(place, false)))],
			);
			let expr = Expr::Block(nodes(vec![
				Expr::Let(0, node(Expr::Array(vec![Item::One(node(int(1)))]))),
				Expr::Catch {
					body: node(call),
					slot: None,
					handler: node(Expr::none()),
				},
				Expr::Local(0),
			]));
			assert_eq!(
				run(&mut host, expr, 1),
				Ok(Value::array(vec![Value::int(1), Value::int(9)]))
			);
		}
	}

	#[test]
	fn calls_bind_arguments_and_defaults() {
		let mut host = Functions::default();
		host.0.insert(FnKey(0, 1), Arc::new(add()));
		let call = Expr::CallFunction(
			FnKey(0, 1),
			vec![Arg::Value(node(int(2))), Arg::Value(node(int(4)))],
		);
		assert_eq!(run(&mut host, call, 0), Ok(Value::int(6)));
		let call = Expr::CallFunction(FnKey(0, 1), vec![Arg::Value(node(int(2))), Arg::Default]);
		assert_eq!(run(&mut host, call, 0), Ok(Value::int(12)));
	}

	#[test]
	fn borrowed_results_keep_the_evaluated_slot_and_export_only_data() {
		let mut host = Functions::default();
		let key = FnKey(0, 90);
		host.0.insert(
			key,
			Arc::new(Function {
				name: "first".into(),
				params: vec![Param {
					slot: 0,
					default: Some(node(Expr::Array(vec![Item::One(node(int(7)))]))),
				}],
				captures: Vec::new(),
				slots: 1,
				body: node(Expr::Borrow(
					Place {
						slot: 0,
						steps: vec![Step::Index(node(int(0)))],
					},
					false,
				)),
				nodes: take_nodes(),
			}),
		);
		let owner = Place {
			slot: 0,
			steps: Vec::new(),
		};
		let reference = Place {
			slot: 1,
			steps: Vec::new(),
		};
		let expr = Expr::Block(nodes(vec![
			Expr::Let(0, node(Expr::Array(vec![Item::One(node(int(7)))]))),
			Expr::Let(
				1,
				node(Expr::CallFunction(
					key,
					vec![Arg::Value(node(Expr::Borrow(owner, false)))],
				)),
			),
			Expr::Assign(reference, node(int(9))),
			Expr::Local(0),
		]));
		assert_eq!(
			run(&mut host, expr, 2),
			Ok(Value::array(vec![Value::int(9)]))
		);
		// The public host entry has no lowered caller argument slot; it creates
		// one, and materializes the reference before disposing its root frame.
		let function = Value::Function(Arc::new(crate::value::Closure {
			function: key,
			captured: Vec::new(),
			bound: Vec::new(),
		}));
		let value = Interpreter::new(&mut host, Limits::default())
			.call_value(&function, vec![Value::array(vec![Value::int(9)])]);
		assert_eq!(value, Ok(Value::int(9)));
		let omitted = Expr::Dereference(node(Expr::CallFunction(key, vec![Arg::Default])));
		assert_eq!(run(&mut host, omitted, 0), Ok(Value::int(7)));
	}

	#[test]
	fn borrowed_indices_are_evaluated_once_and_stale_frames_are_errors() {
		let mut host = Functions::default();
		let expr = Expr::Block(nodes(vec![
			Expr::Let(
				0,
				node(Expr::Array(vec![
					Item::One(node(int(7))),
					Item::One(node(int(9))),
				])),
			),
			Expr::Let(1, node(int(0))),
			Expr::Let(
				2,
				node(Expr::Borrow(
					Place {
						slot: 0,
						steps: vec![Step::Index(node(Expr::Local(1)))],
					},
					false,
				)),
			),
			Expr::Assign(
				Place {
					slot: 1,
					steps: Vec::new(),
				},
				node(int(1)),
			),
			Expr::Local(2),
		]));
		assert_eq!(run(&mut host, expr, 3), Ok(Value::int(7)));
		let key = FnKey(0, 91);
		host.0.insert(
			key,
			Arc::new(Function {
				name: "invalid escape".into(),
				params: Vec::new(),
				captures: Vec::new(),
				slots: 1,
				body: node(Expr::Block(nodes(vec![
					Expr::Let(0, node(int(7))),
					Expr::Borrow(
						Place {
							slot: 0,
							steps: Vec::new(),
						},
						false,
					),
				]))),
				nodes: take_nodes(),
			}),
		);
		let escaped = Expr::Dereference(node(Expr::CallFunction(key, Vec::new())));
		assert!(
			matches!(run(&mut host, escaped, 0), Err(Error::Stop(message)) if message.contains("outlived its collection"))
		);
	}

	#[test]
	fn deep_calls_defaults_and_callbacks_use_the_explicit_stack() {
		std::thread::Builder::new()
			.stack_size(256 << 10)
			.spawn(|| {
				for mode in ["direct", "value", "callback", "default", "mutual"] {
					let mut host = Functions::default();
					for (key, next) in [(FnKey(0, 10), FnKey(0, 11)), (FnKey(0, 11), FnKey(0, 10))]
					{
						let next = if mode == "mutual" { next } else { key };
						let argument =
							Expr::Arith(ArithOp::Subtract, INTEGER, local(0), node(int(1)));
						let call = match mode {
							"value" => Expr::Call(
								node(Expr::Function(next)),
								vec![Arg::Value(node(argument))],
							),
							"callback" => Expr::Builtin(
								"Array#get",
								nodes(vec![
									Expr::Builtin(
										"Array#map",
										nodes(vec![
											Expr::Array(vec![Item::One(node(argument))]),
											Expr::Function(next),
										]),
									),
									int(0),
								]),
							),
							"default" => Expr::CallFunction(
								next,
								vec![Arg::Value(node(argument)), Arg::Default],
							),
							_ => Expr::CallFunction(next, vec![Arg::Value(node(argument))]),
						};
						let result = Expr::If(
							node(Expr::Compare(CompareOp::Greater, local(0), node(int(0)))),
							node(Expr::Arith(ArithOp::Add, INTEGER, node(int(1)), node(call))),
							Some(node(int(0))),
						);
						let mut params = vec![Param {
							slot: 0,
							default: None,
						}];
						let (body, slots) = if mode == "default" {
							params.push(Param {
								slot: 1,
								default: Some(node(result)),
							});
							(Expr::Local(1), 2)
						} else {
							(result, 1)
						};
						host.0.insert(
							key,
							Arc::new(Function {
								name: mode.into(),
								params,
								captures: Vec::new(),
								slots,
								body: node(body),
								nodes: take_nodes(),
							}),
						);
					}
					let call = |n| {
						Expr::CallFunction(
							FnKey(0, 10),
							if mode == "default" {
								vec![Arg::Value(node(int(n))), Arg::Default]
							} else {
								vec![Arg::Value(node(int(n)))]
							},
						)
					};
					assert_eq!(
						run(&mut host, call(9_000), 0),
						Ok(Value::int(9_000)),
						"{mode}"
					);
					let limits = Limits {
						depth: 2_000,
						..Limits::default()
					};
					let mut interpreter = Interpreter::new(&mut host, limits);
					assert_eq!(
						interpreter.evaluate(code(call(9_000), 0)),
						Err(Error::Depth(2_000)),
						"{mode}"
					);
					assert_eq!(
						interpreter.evaluate(code(call(3), 0)),
						Ok(Value::int(3)),
						"{mode}"
					);
				}
			})
			.unwrap()
			.join()
			.unwrap();
	}

	#[test]
	fn deep_thrown_errors_unwind_to_their_handler() {
		std::thread::Builder::new()
			.stack_size(256 << 10)
			.spawn(|| {
				let mut host = Functions::default();
				let error = Value::error("DeepError", Vec::new());
				host.0.insert(
					FnKey(0, 12),
					Arc::new(Function {
						name: "fail".into(),
						params: vec![Param {
							slot: 0,
							default: None,
						}],
						captures: Vec::new(),
						slots: 1,
						body: node(Expr::If(
							node(Expr::Compare(CompareOp::Greater, local(0), node(int(0)))),
							node(Expr::CallFunction(
								FnKey(0, 12),
								vec![Arg::Value(node(Expr::Arith(
									ArithOp::Subtract,
									INTEGER,
									local(0),
									node(int(1)),
								)))],
							)),
							Some(node(Expr::Throw(node(Expr::Const(error.clone()))))),
						)),
						nodes: take_nodes(),
					}),
				);
				let caught = Expr::Catch {
					body: node(Expr::CallFunction(
						FnKey(0, 12),
						vec![Arg::Value(node(int(9_000)))],
					)),
					slot: Some(0),
					handler: local(0),
				};
				assert_eq!(run(&mut host, caught, 1), Ok(error));
			})
			.unwrap()
			.join()
			.unwrap();
	}

	#[test]
	fn preparation_and_continuations_do_not_consume_evaluation_steps() {
		let mut host = Functions::default();
		host.0.insert(FnKey(0, 1), Arc::new(add()));
		let call = Expr::CallFunction(FnKey(0, 1), vec![Arg::Value(node(int(2))), Arg::Default]);
		let mut interpreter = Interpreter::new(&mut host, Limits::default());
		assert_eq!(interpreter.evaluate(code(call, 0)), Ok(Value::int(12)));
		assert_eq!(interpreter.steps(), 6);
		let mapped = Expr::Builtin(
			"Array#map",
			nodes(vec![
				Expr::Array(vec![Item::One(node(int(1))), Item::One(node(int(2)))]),
				Expr::Function(FnKey(0, 1)),
			]),
		);
		let mut interpreter = Interpreter::new(&mut host, Limits::default());
		assert_eq!(
			interpreter
				.evaluate(code(mapped, 0))
				.map(|value| value.to_text()),
			Ok("[1, 3]".into())
		);
		assert_eq!(interpreter.steps(), 11);
	}

	#[test]
	fn callback_builtins_preserve_results_and_atomic_mutations() {
		let mut host = Functions::default();
		for (key, slots) in [(20, 1), (21, 2), (22, 2), (23, 1)] {
			// each body is built with its function: a function owns its nodes
			let body = match key {
				20 => Expr::Equals(
					node(Expr::Arith(
						ArithOp::Remainder,
						INTEGER,
						local(0),
						node(int(2)),
					)),
					node(int(0)),
					false,
				),
				21 => Expr::Arith(ArithOp::Add, INTEGER, local(0), local(1)),
				22 => Expr::Arith(ArithOp::Subtract, INTEGER, local(0), local(1)),
				_ => Expr::If(
					node(Expr::Equals(local(0), node(int(2)), false)),
					node(Expr::Throw(node(Expr::Const(Value::error(
						"Bad",
						Vec::new(),
					))))),
					Some(node(Expr::Const(Value::Boolean(true)))),
				),
			};
			host.0.insert(
				FnKey(0, key),
				Arc::new(Function {
					name: "callback".into(),
					params: (0..slots)
						.map(|slot| Param {
							slot,
							default: None,
						})
						.collect(),
					captures: Vec::new(),
					slots,
					body: node(body),
					nodes: take_nodes(),
				}),
			);
		}
		let values = || {
			Expr::Array(
				[1, 2, 3, 4]
					.into_iter()
					.map(|n| Item::One(node(int(n))))
					.collect(),
			)
		};
		let callback = |key| Expr::Function(FnKey(0, key));
		for (path, expected) in [
			("Array#filter", "[2, 4]"),
			("Array#find", "2"),
			("Array#some", "true"),
			("Array#every", "false"),
		] {
			let expression = Expr::Builtin(path, nodes(vec![values(), callback(20)]));
			assert_eq!(
				run(&mut host, expression, 0).map(|value| value.to_text()),
				Ok(expected.into())
			);
		}
		let reduce = Expr::Builtin("Array#reduce", nodes(vec![values(), callback(21), int(0)]));
		assert_eq!(run(&mut host, reduce, 0), Ok(Value::int(10)));
		let set = Expr::Set(
			[1, 2, 3, 4]
				.into_iter()
				.map(|n| Item::One(node(int(n))))
				.collect(),
		);
		let filtered = Expr::Builtin("Set#filter", nodes(vec![set, callback(20)]));
		assert_eq!(
			run(&mut host, filtered, 0),
			Ok(Value::Set(Arc::new(vec![Value::int(2), Value::int(4)])))
		);
		host.0.insert(
			FnKey(0, 24),
			Arc::new(Function {
				name: "evenKeyWithValue".into(),
				params: (0..2)
					.map(|slot| Param {
						slot,
						default: None,
					})
					.collect(),
				captures: Vec::new(),
				slots: 2,
				body: node(Expr::If(
					node(Expr::CallFunction(FnKey(0, 20), vec![Arg::Value(local(0))])),
					node(Expr::Equals(
						local(1),
						node(Expr::Arith(
							ArithOp::Multiply,
							INTEGER,
							local(0),
							node(int(10)),
						)),
						false,
					)),
					Some(node(Expr::Const(Value::Boolean(false)))),
				)),
				nodes: take_nodes(),
			}),
		);
		let map = Expr::Map(
			[1, 2]
				.into_iter()
				.map(|n| Item::One(node(Expr::Tuple(nodes(vec![int(n), int(n * 10)])))))
				.collect(),
		);
		let filtered = Expr::Builtin("Map#filter", nodes(vec![map, callback(24)]));
		assert_eq!(
			run(&mut host, filtered, 0),
			Ok(Value::Map(Arc::new(vec![(Value::int(2), Value::int(20))])))
		);
		for compare in [None, Some(callback(22))] {
			let mut arguments = vec![Expr::Array(
				[3, 1, 2]
					.into_iter()
					.map(|n| Item::One(node(int(n))))
					.collect(),
			)];
			arguments.extend(compare);
			assert_eq!(
				run(&mut host, Expr::Builtin("Array#sort", nodes(arguments)), 0)
					.map(|value| value.to_text()),
				Ok("[1, 2, 3]".into())
			);
		}
		let place = Place {
			slot: 0,
			steps: Vec::new(),
		};
		let unchanged = Expr::Block(nodes(vec![
			Expr::Let(0, node(values())),
			Expr::Catch {
				body: node(Expr::Mutate(
					"Array#deleteWhere",
					place.clone(),
					nodes(vec![callback(23)]),
				)),
				slot: None,
				handler: node(Expr::none()),
			},
			Expr::Read(place.clone()),
		]));
		assert_eq!(
			run(&mut host, unchanged, 1).map(|value| value.to_text()),
			Ok("[1, 2, 3, 4]".into())
		);
		let changed = Expr::Block(nodes(vec![
			Expr::Let(0, node(values())),
			Expr::Mutate(
				"Array#deleteWhere",
				place.clone(),
				nodes(vec![callback(20)]),
			),
			Expr::Mutate(
				"Array#sortInPlace",
				place.clone(),
				nodes(vec![callback(22)]),
			),
			Expr::Read(place),
		]));
		assert_eq!(
			run(&mut host, changed, 1).map(|value| value.to_text()),
			Ok("[1, 3]".into())
		);
	}

	#[test]
	fn arithmetic_follows_the_target() {
		let mut host = Functions::default();
		let big = Expr::Const(Value::Integer(I256::from(1i64 << 53)));
		// fine on native, an overflow on JavaScript (D49)
		let native = Expr::Arith(ArithOp::Add, INTEGER, node(big.clone()), node(int(1)));
		assert!(run(&mut host, native, 0).is_ok());
		let js = Expr::Arith(ArithOp::Add, js_integer(), node(big), node(int(1)));
		assert!(matches!(run(&mut host, js, 0), Err(Error::Overflow(_))));
		let divide = Expr::Arith(ArithOp::IntegerDivide, INTEGER, node(int(-7)), node(int(2)));
		assert_eq!(run(&mut host, divide, 0), Ok(Value::int(-4)));
		let remainder = Expr::Arith(ArithOp::Remainder, INTEGER, node(int(-7)), node(int(2)));
		assert_eq!(run(&mut host, remainder, 0), Ok(Value::int(1)));
		let zero = Expr::Arith(ArithOp::IntegerDivide, INTEGER, node(int(1)), node(int(0)));
		assert!(matches!(run(&mut host, zero, 0), Err(Error::Thrown(_))));
		let float = Expr::Arith(ArithOp::Divide, INTEGER, node(int(1)), node(int(4)));
		assert_eq!(run(&mut host, float, 0), Ok(Value::Float(0.25)));
	}

	#[test]
	fn loops_mutations_and_templates() {
		let mut host = Functions::default();
		// mutable result = ""; for i in 0..3 { result += "ab" }; mutable list = []; list.push(…)
		let program = Expr::Block(nodes(vec![
			Expr::Let(0, node(Expr::Const(Value::string("")))),
			Expr::Let(2, node(Expr::Array(Vec::new()))),
			Expr::For {
				utf8: false,
				item: Some(1),
				index: None,
				iterable: node(Expr::Range(Some(node(int(0))), Some(node(int(3))), false)),
				body: node(Expr::Block(nodes(vec![
					Expr::Assign(
						Place {
							slot: 0,
							steps: Vec::new(),
						},
						node(Expr::Template(vec![
							Part::Value(node(Expr::Local(0))),
							Part::Text(Arc::from("ab")),
						])),
					),
					Expr::Mutate(
						"Array#push",
						Place {
							slot: 2,
							steps: Vec::new(),
						},
						nodes(vec![Expr::Local(1)]),
					),
				]))),
			},
			Expr::Tuple(nodes(vec![Expr::Local(0), Expr::Local(2)])),
		]));
		assert_eq!(
			run(&mut host, program, 3).map(|value| value.to_text()),
			Ok("(\"ababab\", [0, 1, 2])".to_string())
		);
	}

	#[test]
	fn copies_are_independent() {
		let mut host = Functions::default();
		// let a = { x = 1 }; mutable b = a; b.x = 2; (a.x, b.x)
		let program = Expr::Block(nodes(vec![
			Expr::Let(
				0,
				node(Expr::Const(Value::object(vec![("x", Value::int(1))]))),
			),
			Expr::Let(1, local(0)),
			Expr::Assign(
				Place {
					slot: 1,
					steps: vec![Step::Field(Arc::from("x"))],
				},
				node(int(2)),
			),
			Expr::Tuple(nodes(vec![
				Expr::Field(local(0), Arc::from("x"), false),
				Expr::Field(local(1), Arc::from("x"), false),
			])),
		]));
		assert_eq!(
			run(&mut host, program, 2).map(|value| value.to_text()),
			Ok("(1, 2)".to_string())
		);
	}

	#[test]
	fn closures_and_callbacks() {
		let mut host = Functions::default();
		// (n) => n * factor, with `factor` captured
		host.0.insert(
			FnKey(0, 2),
			Arc::new(Function {
				name: "<lambda>".into(),
				params: vec![Param {
					slot: 0,
					default: None,
				}],
				captures: vec![1],
				slots: 2,
				body: node(Expr::Arith(ArithOp::Multiply, INTEGER, local(0), local(1))),
				nodes: take_nodes(),
			}),
		);
		let program = Expr::Block(nodes(vec![
			Expr::Let(0, node(int(3))),
			Expr::Builtin(
				"Array#map",
				nodes(vec![
					Expr::Array(vec![Item::One(node(int(1))), Item::One(node(int(2)))]),
					Expr::Closure {
						function: FnKey(0, 2),
						captures: vec![0],
						borrowed: false,
					},
				]),
			),
		]));
		assert_eq!(
			run(&mut host, program, 1).map(|value| value.to_text()),
			Ok("[3, 6]".to_string())
		);
	}

	#[test]
	fn the_budget_and_the_depth_are_bounded() {
		let mut host = Functions::default();
		let forever = Expr::Loop(node(Expr::Block(Vec::new())));
		let limits = Limits {
			steps: 10_000,
			depth: 50,
			..Limits::default()
		};
		let result = Interpreter::new(&mut host, limits).evaluate(code(forever, 0));
		assert_eq!(result, Err(Error::Steps(10_000)));
		// function loop = (n) => loop(n + 1)
		host.0.insert(
			FnKey(0, 3),
			Arc::new(Function {
				name: "loop".into(),
				params: vec![Param {
					slot: 0,
					default: None,
				}],
				captures: Vec::new(),
				slots: 1,
				body: node(Expr::CallFunction(
					FnKey(0, 3),
					vec![Arg::Value(node(Expr::Arith(
						ArithOp::Add,
						INTEGER,
						local(0),
						node(int(1)),
					)))],
				)),
				nodes: take_nodes(),
			}),
		);
		let call = code(
			Expr::CallFunction(FnKey(0, 3), vec![Arg::Value(node(int(1)))]),
			0,
		);
		let result = Interpreter::new(&mut host, limits).evaluate(Arc::clone(&call));
		assert_eq!(result, Err(Error::Depth(50)));
		// The configured call limit does not depend on the evaluation
		// thread's native stack or the process's address-space limit.
		let result =
			on_large_stack(|| Interpreter::new(&mut host, Limits::default()).evaluate(call));
		assert_eq!(result, Err(Error::Depth(Limits::default().depth)));
	}

	#[test]
	fn the_memory_is_bounded() {
		let mut host = Functions::default();
		let text = Place {
			slot: 0,
			steps: Vec::new(),
		};
		// mutable text = "ab"; loop { text += text }
		let doubling = Expr::Block(nodes(vec![
			Expr::Let(0, node(Expr::Const(Value::string("ab")))),
			Expr::Loop(node(Expr::Assign(
				text.clone(),
				node(Expr::Template(vec![
					Part::Value(node(Expr::Read(text.clone()))),
					Part::Value(node(Expr::Read(text))),
				])),
			))),
		]));
		let limits = Limits {
			memory: 1 << 20,
			..Limits::default()
		};
		let result = Interpreter::new(&mut host, limits).evaluate(code(doubling, 1));
		assert_eq!(result, Err(Error::Memory(1 << 20)));
		// the items of a range are not built by a loop, but are by a spread
		let range = |end: i64| Expr::Range(Some(node(int(0))), Some(node(int(end))), false);
		let looped = Expr::For {
			utf8: false,
			item: Some(0),
			index: None,
			iterable: node(range(1 << 40)),
			body: node(Expr::Break(None)),
		};
		assert_eq!(run(&mut host, looped, 1), Ok(Value::None));
		let spread = Expr::Array(vec![Item::Spread(node(range(1 << 40)))]);
		assert!(matches!(run(&mut host, spread, 0), Err(Error::Memory(_))));
	}

	#[test]
	fn a_collection_is_changed_in_place() {
		let mut host = Functions::default();
		let items = Place {
			slot: 0,
			steps: Vec::new(),
		};
		// mutable items = []; for index in 0..200_000 { items.push(index) }; items.length
		// (a copy per push would take minutes)
		let program = Expr::Block(nodes(vec![
			Expr::Let(0, node(Expr::Array(Vec::new()))),
			Expr::For {
				utf8: false,
				item: Some(1),
				index: None,
				iterable: node(Expr::Range(
					Some(node(int(0))),
					Some(node(int(200_000))),
					false,
				)),
				body: node(Expr::Mutate(
					"Array#push",
					items.clone(),
					nodes(vec![Expr::Local(1)]),
				)),
			},
			Expr::Builtin("Array#length", nodes(vec![Expr::Read(items)])),
		]));
		assert_eq!(run(&mut host, program, 2), Ok(Value::int(200_000)));
	}

	/// Evaluations from many threads run on the pool, borrowing from their
	/// callers; a panic is resumed in its caller; the threads are reused.
	#[test]
	fn evaluations_run_in_parallel_on_reused_threads() {
		let counted = std::sync::atomic::AtomicUsize::new(0);
		std::thread::scope(|scope| {
			for thread in 0..16usize {
				let counted = &counted;
				scope.spawn(move || {
					for step in 0..20usize {
						let local = vec![thread; step + 1];
						let sum = on_large_stack(|| {
							assert!(ON_LARGE_STACK.get());
							// nested: in place
							on_large_stack(|| local.iter().sum::<usize>())
						});
						assert_eq!(sum, thread * (step + 1));
						counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
					}
				});
			}
		});
		assert_eq!(counted.into_inner(), 16 * 20);
		let panicked = std::panic::catch_unwind(|| on_large_stack(|| panic!("in the evaluation")));
		let message = panicked.unwrap_err();
		assert_eq!(message.downcast_ref::<&str>(), Some(&"in the evaluation"));
		// the pool survived the panic
		assert_eq!(on_large_stack(|| 2 + 2), 4);
		let state = Pool::get().lock();
		assert!(state.threads >= 1 && state.threads <= state.most);
	}

	#[test]
	fn errors_are_thrown_and_caught() {
		let mut host = Functions::default();
		let parse = || {
			Expr::Builtin(
				"Integer.parse",
				nodes(vec![Expr::Const(Value::string("x"))]),
			)
		};
		let result = run(&mut host, parse(), 0);
		assert!(
			matches!(&result, Err(Error::Thrown(error)) if error.to_text().starts_with("ParseError"))
		);
		let caught = Expr::Catch {
			body: node(parse()),
			slot: Some(0),
			handler: node(int(0)),
		};
		assert_eq!(run(&mut host, caught, 1), Ok(Value::int(0)));
		let impure = Expr::Impure(Arc::from("console.log"));
		assert_eq!(
			run(&mut host, impure, 0),
			Err(Error::Impure("console.log".into()))
		);
		let compare = Expr::Compare(CompareOp::Less, node(int(1)), node(int(2)));
		assert_eq!(run(&mut host, compare, 0), Ok(Value::Boolean(true)));
	}
}
