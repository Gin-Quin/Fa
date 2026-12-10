//! Async: `await`, `start`, `start do`, tasks and the async summaries
//! (`design/async.md` §1–§2, `documentation/advanced/concurrency.md`).
//!
//! - **Async contexts**: the body of an `async function`, an async lambda,
//!   a `start do` block, a test, and the top level of a standalone file.
//!   `await` elsewhere (a function or lambda that isn't `async`, a parallel
//!   body, `watch`, `derived`) is `CONC014`.
//! - **`await`** takes a call of an `async` function (or of a primitive
//!   that waits: `lock`, `send`, `receive`, `Task.yield`, `sleep`, a worker
//!   method), or a `Task`, which it consumes (`MEM002` afterwards). A call
//!   of a function that isn't `async` is `CONC015` ("call it directly"),
//!   unless it returns a `Task` (`await Task.all(…)`). Awaiting a task adds
//!   its errors, and `Cancelled` when it may have been cancelled (A11).
//! - **`start`** takes any call, or a `do` block (an async context, walked
//!   like a closure: [`Walker::check_start_do`]). It gives a
//!   `Task(T) throws E`: the errors of the call go to the task, not to the
//!   code around it. A `start` statement is **detached**: it can't throw
//!   (`CONC016`), and its `do` block copies what it captures.
//! - **Summaries** (`AsyncSummary`, §2.1): every call is recorded in the
//!   function being walked ([`Acc`]) with its mode (blocking, awaited,
//!   started, a lambda created); the calls of primitives and of other
//!   files' functions are merged at once, the calls of this file's
//!   functions at the end of the file ([`Walker::finish_tasks`]), by a
//!   fixpoint that settles recursive cycles. A blocking call whose callee
//!   can't be called blocking on the target is `CONC010`, with the call
//!   chain down to the primitive.

use rustc_hash::FxHashMap;

use crate::analysis::{
	Argument, AsyncMethod, AsyncSummary, AwaitInfo, AwaitKind, CallInfo, Callee, StartInfo,
	TargetSet,
};
use crate::builtins;
use crate::check::reactivity::{FLUSHED, REACTIVE};
use crate::check::task_methods::{AsyncCall, AsyncCallee};
use crate::check::{BodyCx, FnCx, Walker};
use crate::diagnostics::codes::advanced::{
	CONC010, CONC014, CONC015, CONC016, CONC017, CONC018, CONC019, REF013,
};
use crate::diagnostics::codes::types::{FN063, FN084};
use crate::diagnostics::codes::values::{E_ERR_8, E_TYPE_1};
use crate::diagnostics::{Fix, SourceSpan};
use crate::ids::{ModuleId, NodeId, ParamId, PlaceId, ScopeId, SymbolId, TypeId};
use crate::modules::{FileRole, ResultBorrow};
use crate::symbols::{Resolution, ScopeKind, SymbolKind};
use crate::syntax::{NodeList, View};
use crate::types::{CollKind, FieldFlags, SyncKind, TypeFlags, TypeKind};

/// The key of the top level of a file in `Interface::async_summaries`.
pub const TOP_LEVEL: NodeId = NodeId(u32::MAX);

/// How a call is made.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum Mode {
	/// Called blocking: its synchronous instance runs.
	Blocking,
	/// `await f()`.
	Awaited,
	/// `start f()`.
	Started,
	/// A lambda created here (it runs during the call it is given to).
	Created,
}

/// What a function being walked contributes to its summary.
#[derive(Clone, Debug, Default)]
pub struct Acc {
	/// Its own part: primitives, other files' functions, `start`s. Its
	/// `suspends` means "awaits something that may suspend".
	pub own: AsyncSummary,
	/// The calls of this file's functions (by lambda node), with their
	/// mode and the callee's name.
	pub deps: Vec<(NodeId, Mode, String)>,
}

impl Acc {
	/// A new accumulator: no effect, blocking everywhere.
	pub fn new() -> Self {
		Self::default()
	}
}

/// A function of the file whose body was walked.
#[derive(Clone, Debug)]
struct Walked {
	/// Declared `async` (or an async context: test, `start do`, top level).
	is_async: bool,
	/// What its body contributes.
	acc: Acc,
}

/// The async state of the walk of a file.
#[derive(Default)]
pub(crate) struct TaskState {
	/// The calls awaited or started (the others are blocking).
	modes: FxHashMap<NodeId, Mode>,
	/// The errors of each started call: they belong to the task.
	start_errors: FxHashMap<NodeId, TypeId>,
	/// What the top level contributes.
	top: Acc,
	/// The functions walked, by lambda node (also `start do`s and tests).
	walked: FxHashMap<NodeId, Walked>,
	/// The blocking calls of this file's functions: `(call, callee key,
	/// callee name)`, checked once the summaries are settled.
	blocking_calls: Vec<(NodeId, NodeId, String)>,
	/// Call vertices specialize conditional method restrictions in the fixpoint.
	calls: FxHashMap<NodeId, AsyncCall>,
	/// The awaited calls of this file's functions: `(await, callee key)`.
	awaited_calls: Vec<(NodeId, NodeId)>,
	/// What each kept task uses, by `start` node (A2).
	borrows: FxHashMap<NodeId, Borrow>,
	/// The places the effects of the call being started change.
	collected: Option<Vec<PlaceId>>,
	/// The places written since the last call ended, with the node writing
	/// each (a call: its effects).
	pub(super) written: Vec<(NodeId, PlaceId)>,
	/// The tasks moved into each combinator call (`Task.all(…)`), and the
	/// task each call whose result borrows its arguments makes (`[call]`).
	groups: FxHashMap<NodeId, Vec<NodeId>>,
	/// The tasks assigned to each local task (`task = start …`).
	assigned: FxHashMap<SymbolId, Vec<NodeId>>,
	/// The arguments given to parameters whose task ends in the call
	/// (`ending_arguments`): the call's result doesn't hold their tasks.
	ending: rustc_hash::FxHashSet<NodeId>,
	/// The functions walked that call one being walked, directly or not,
	/// with the lowest position in `walking_functions` they reach: their
	/// facts may grow until the function there ends (a cycle's low link).
	cycle_low: FxHashMap<NodeId, usize>,
	/// A parameter of a cycle's callee, the parameter of the caller whose
	/// argument it receives in a returned task (used as much when it is),
	/// and where the cycle settles.
	cycle_edges: Vec<(SymbolId, SymbolId, usize)>,
	/// The diagnostics that hold if their condition does.
	conditional: Vec<Conditional>,
	/// The places lent to code that may wait, and whether another task may
	/// change them (`Walker::finish_flushed_references`).
	lent: Vec<(NodeId, PlaceId, bool)>,
	/// The last flow round numbered, and the open ones.
	rounds: (u32, Vec<u32>),
	/// The name each `start` node is declared with (`let task = start …`),
	/// recorded when it is checked, for messages.
	labels: FxHashMap<NodeId, crate::syntax::Name>,
	/// The calls checked so far that get a requirement from a `provide`
	/// (`requirements.rs`): a `start do` compares it before and after its body.
	pub(super) provided_calls: u32,
	/// The `start` awaited right away being checked (`await start f(…)`):
	/// it ends within its statement (A15).
	awaited_start: Option<NodeId>,
	/// The names used in the bodies of the file's functions, lambdas,
	/// `start do` blocks and tests (computed at the first back-edge of a
	/// loop of the top level or of a test): a module-level value whose name
	/// is not among them only changes by the code of the top level.
	other_code_names: Option<std::collections::HashSet<String>>,
}

/// What a call calls, for the summaries.
enum Target {
	/// A primitive that waits: its name and where it can block.
	Primitive(&'static str, TargetSet),
	/// A method of a worker (it waits for the worker's thread).
	Worker,
	/// A function of this file: its lambda node and name.
	Local(NodeId, String),
	/// A function of another file: its summary and name.
	External(
		Option<AsyncSummary>,
		Vec<ParamId>,
		String,
		Option<(ModuleId, NodeId)>,
	),
	/// A method called through a generic constraint.
	Method(AsyncMethod),
	/// A function value of an `async` type.
	AsyncValue,
	/// Anything else: no wait.
	Plain,
}

/// The primitive a built-in path is, with the targets where it can block.
fn primitive(path: &str) -> Option<(&'static str, TargetSet)> {
	Some(match path {
		"Mutex#lock" => ("Mutex.lock", TargetSet::NATIVE),
		"Channel#send" => ("Channel.send", TargetSet::NATIVE),
		"Channel#receive" => ("Channel.receive", TargetSet::NATIVE),
		"Task.yield" => ("Task.yield", TargetSet::all()),
		"std.time.sleep" => (
			"sleep",
			TargetSet::NATIVE | TargetSet::BUN | TargetSet::NODE,
		),
		// the file system: blocking wherever it exists (not on `web`)
		"File.read" => ("File.read", TargetSet::all() - TargetSet::WEB),
		"File.readText" => ("File.readText", TargetSet::all() - TargetSet::WEB),
		"File.write" => ("File.write", TargetSet::all() - TargetSet::WEB),
		"File.writeText" => ("File.writeText", TargetSet::all() - TargetSet::WEB),
		// sockets: blocking natively only (async on `bun` and `node`)
		"TcpListener#accept" => ("TcpListener.accept", TargetSet::NATIVE),
		"TcpStream.connect" => ("TcpStream.connect", TargetSet::NATIVE),
		"TcpStream#read" => ("TcpStream.read", TargetSet::NATIVE),
		"TcpStream#write" => ("TcpStream.write", TargetSet::NATIVE),
		// it waits while the pool's queue is full (`maxQueueSize`): blocking
		// natively (the pools exist only there)
		"WorkerPool#submit" => ("WorkerPool.submit", TargetSet::NATIVE),
		_ => return None,
	})
}

/// Merges the summary `dep` of a callee called with `mode` into `into`.
fn merge(into: &mut AsyncSummary, dep: &AsyncSummary, mode: Mode, name: &str, is_async: bool) {
	if mode == Mode::Awaited && dep.suspends && is_async && !into.suspends {
		into.suspends = true;
		if into.reason.is_none() {
			into.reason = Some(match &dep.reason {
				Some(reason) => format!("awaits `{name}`, which {reason}"),
				None => format!("awaits `{name}`"),
			});
		}
	}
	if dep.starts && !into.starts {
		into.starts = true;
		if into.reason.is_none() {
			into.reason = Some(match &dep.reason {
				Some(reason) => format!("calls `{name}`, which {reason}"),
				None => format!("calls `{name}`, which starts a task"),
			});
		}
	}
	into.merge_blocking(dep, name);
}

/// Removes targets from a summary's `blocking`, with the reason.
fn block(into: &mut AsyncSummary, blocking: TargetSet, chain: impl FnOnce() -> String) {
	let removed = into.blocking - blocking;
	if !removed.is_empty() {
		into.blocking -= removed;
		into.blocked_by.push((removed, chain()));
	}
}

/// The fix of `CONC017` for what a detached task can't copy.
const GIVE_OWNED_VALUES: &str = "keep the task and await it, or give it values it can own";

impl Walker<'_> {
	// ── contexts ──────────────────────────────────────────────────────────

	/// Whether the code being walked is an async context: an `async`
	/// function or lambda, a `start do`, a test, the top level of a
	/// standalone file. Never a parallel body, `watch` or `derived`.
	pub(crate) fn in_async_context(&self) -> bool {
		if self.in_parallel_body() {
			return false;
		}
		match self.body.functions.last() {
			Some(cx) => cx.reactive.is_none() && (cx.is_async || cx.test),
			None => self.s.role(self.file) == FileRole::Program,
		}
	}

	/// The accumulator of the code being walked.
	fn acc(&mut self) -> &mut Acc {
		match self.body.functions.last_mut() {
			Some(cx) => &mut cx.async_acc,
			None => &mut self.tasks.top,
		}
	}

	/// The analysis target as a set.
	fn current_target(&self) -> TargetSet {
		TargetSet::named(self.s.target())
	}

	// ── await ─────────────────────────────────────────────────────────────

	/// `await value`.
	pub(super) fn check_await(
		&mut self,
		n: NodeId,
		value: NodeId,
		expected: Option<TypeId>,
	) -> TypeId {
		let in_context = self.in_async_context();
		if !in_context && self.reported_once.insert((n, CONC014.id)) {
			let message = self.await_context_message();
			let diagnostic = self.diagnostic(&CONC014, n, message);
			self.report(diagnostic);
		}
		let operand = self.strip_groups(value);
		// `await try f()`: the `try` goes first (errors.md, `E-ERR-8`)
		// (reported once the operand is checked: its fix reads its type)
		let misordered = match self.view(self.parenthesized(value)) {
			View::Try(inner) => Some(inner),
			_ => None,
		}
		.filter(|_| self.reported_once.insert((n, E_ERR_8.id)));
		let ty = match self.view(operand) {
			View::Call { callee, .. } => {
				self.tasks.modes.insert(operand, Mode::Awaited);
				let ty = self.check(value, expected);
				self.await_call(n, operand, callee, ty)
			}
			View::Start(_) => {
				let outer = self.tasks.awaited_start.replace(operand);
				let ty = self.check(value, None);
				self.tasks.awaited_start = outer;
				self.await_task(n, operand, ty, true)
			}
			_ => {
				let ty = self.check(value, None);
				self.await_task(n, operand, ty, false)
			}
		};
		if let Some(inner) = misordered {
			let text = self.tree.text(inner.index()).to_string();
			let diagnostic = self.diagnostic(
				&E_ERR_8,
				n,
				format!("`try` is written before `await`: write `try await {text}`"),
			);
			let diagnostic = match self.order_fix(n, self.parenthesized(value), inner) {
				Some(fix) => diagnostic.with_fix(fix),
				None => diagnostic,
			};
			self.report(diagnostic);
		}
		// the tasks it certainly awaits end, and their borrows with them,
		// unless its value may hold a task: the borrows pass to that value
		if !self.s.types.may_carry_task(ty) {
			self.end_tasks(&self.certain_tasks(operand));
		}
		// other tasks may run here: what is known of module-level values goes (A2)
		if in_context {
			self.forget_module_facts(n);
			// and the pending `watch` blocks may run (reactivity.rs)
			self.forget_reactive_facts(FLUSHED);
			self.mark_flushed_references(n);
		}
		ty
	}

	/// The message of `CONC014`, for the context of the walk.
	fn await_context_message(&self) -> String {
		if self.in_parallel_body() {
			return "`await` can't be used in the body of a parallel loop: it is not an async context".to_string();
		}
		match self.body.functions.last() {
			Some(cx) if cx.reactive.is_some() => {
				"`await` can't be used in a `watch` block or a `derived` value: they run synchronously".to_string()
			}
			Some(cx) => match cx.symbol {
				Some(symbol) => {
					let name = self
						.s
						.types
						.syms
						.resolve(self.a.symbols.symbol(symbol).name)
						.to_string();
					format!(
						"`await` is only allowed in an async context: declare `async function {name} = …`, or call the function blocking, without `await`"
					)
				}
				None => "`await` is only allowed in an async context: this function isn't `async` (its expected function type isn't), so call it blocking, without `await`".to_string(),
			},
			None => "`await` is only allowed in an async context: a module-level value is initialized blocking; call it without `await`".to_string(),
		}
	}

	/// `await f()`: the call's result, `CONC015` when `f` isn't `async`.
	fn await_call(&mut self, n: NodeId, call: NodeId, callee: NodeId, ty: TypeId) -> TypeId {
		let target = self.call_target(call, callee);
		let callee_ty = self.optional_callable_type(callee);
		let is_async = self.signature_of(callee_ty).is_some_and(|sig| sig.is_async);
		let info = match target {
			Target::Primitive(name, _) => Some(AwaitInfo {
				kind: AwaitKind::Primitive(name),
				suspends: true,
				cancelled: false,
				immediate_task: false,
			}),
			Target::Worker => Some(AwaitInfo {
				kind: AwaitKind::Primitive("worker"),
				suspends: true,
				cancelled: false,
				immediate_task: false,
			}),
			Target::Local(key, _) if is_async => {
				self.tasks.awaited_calls.push((n, key));
				Some(AwaitInfo {
					kind: AwaitKind::Call,
					suspends: false,
					cancelled: false,
					immediate_task: false,
				})
			}
			Target::External(summary, ..) if is_async => Some(AwaitInfo {
				kind: AwaitKind::Call,
				suspends: summary.is_some_and(|summary| summary.suspends),
				cancelled: false,
				immediate_task: false,
			}),
			Target::AsyncValue | Target::Method(_) if is_async => Some(AwaitInfo {
				kind: AwaitKind::FunctionValue,
				suspends: true,
				cancelled: false,
				immediate_task: false,
			}),
			_ => None,
		};
		if let Some(info) = info {
			if !matches!(info.kind, AwaitKind::Primitive(_)) {
				let arguments = self.call_arguments(call);
				self.borrow_arguments(n, &arguments, (true, false, None), &mut Borrow::default());
			}
			self.a.awaits.insert(n, info);
			return self.memo(n, |_| ty);
		}
		// a function that isn't `async` giving a task: `await Task.all(…)`
		if matches!(self.s.types.kind(ty), TypeKind::Task(..)) {
			return self.await_task(n, call, ty, true);
		}
		self.memo(n, |w| {
			if !w.s.types.is_recovering(ty) && !w.s.types.is_recovering(callee_ty) {
				let name = w.tree.text(callee.index()).to_string();
				let message = format!(
					"`{name}` isn't `async`: it never waits, so call it directly, without `await`"
				);
				let diagnostic = w.diagnostic(&CONC015, n, message);
				w.report(diagnostic);
			}
			ty
		})
	}

	/// `await task`: its result; its errors (and `Cancelled`, A11); the
	/// task is consumed. `immediate`: the operand gives a new task (`start
	/// f()`, `Task.all(…)`).
	fn await_task(&mut self, n: NodeId, operand: NodeId, ty: TypeId, immediate: bool) -> TypeId {
		let TypeKind::Task(result, errors) = self.s.types.kind(ty) else {
			return self.memo(n, |w| {
				if !w.s.types.is_recovering(ty) {
					let message = format!(
						"`await` takes a call of an `async` function or a `Task`, not a `{}`",
						w.display(ty)
					);
					let diagnostic = w.diagnostic(&CONC015, n, message);
					w.report(diagnostic);
				}
				TypeId::UNKNOWN
			});
		};
		let local = self.read_local(operand).filter(|&symbol| {
			matches!(
				self.a.symbols.symbol(symbol).kind,
				SymbolKind::Let | SymbolKind::Mutable
			)
		});
		// A11: every task but a fresh one may have been cancelled
		let cancelled = !self.fresh_task(operand);
		let errors = if cancelled {
			let cancelled = self.builtin_error("Cancelled");
			if errors == TypeId::NEVER {
				cancelled
			} else {
				self.s.types.union(&[errors, cancelled])
			}
		} else {
			errors
		};
		self.can_fail(n, errors);
		self.a.awaits.insert(
			n,
			AwaitInfo {
				kind: AwaitKind::Task,
				suspends: true,
				cancelled,
				immediate_task: immediate,
			},
		);
		// awaiting a field moves it out of its local (foreign.rs), and a task
		// declared outside the function is not its own: `move_handles` refuses it
		let outer = local.is_some_and(|symbol| self.is_outer_value(symbol));
		if local.is_none() || outer {
			self.move_handles(&[operand]);
		}
		// awaiting consumes the task
		if let Some(symbol) = local
			&& !outer
			&& self.body.flow.reachable
			&& !self
				.body
				.flow
				.consumed
				.iter()
				.any(|&(other, _)| other == symbol)
		{
			self.body.flow.consumed.push((symbol, n));
		}
		let acc = &mut self.acc().own;
		acc.suspends = true;
		if acc.reason.is_none() {
			acc.reason = Some("awaits a task".to_string());
		}
		// A13: a task received from outside can't be awaited by a blocking call
		if local.is_none() && !immediate {
			block(&mut self.acc().own, TargetSet::empty(), || {
				"awaits a task it receives".to_string()
			});
		}
		self.memo(n, |_| result)
	}

	// ── start ─────────────────────────────────────────────────────────────

	/// Whether a call is the operand of `start` (its callee runs later).
	pub(super) fn is_started_call(&self, call: NodeId) -> bool {
		self.tasks.modes.get(&call) == Some(&Mode::Started)
	}

	/// `start call` or `start do { … }`.
	pub(super) fn check_start(
		&mut self,
		n: NodeId,
		value: NodeId,
		expected: Option<TypeId>,
	) -> TypeId {
		let detached = self.is_statement(n);
		self.label_task(n);
		let operand = self.strip_groups(value);
		let acc = &mut self.acc().own;
		acc.starts = true;
		if acc.reason.is_none() {
			acc.reason = Some("starts a task".to_string());
		}
		match self.view(operand) {
			View::Do(body) => self.check_start_do(n, operand, body, detached, expected),
			View::Call { .. } => {
				self.tasks.modes.insert(operand, Mode::Started);
				self.tasks.start_errors.insert(operand, TypeId::NEVER);
				let expected_result = expected.and_then(|expected| {
					let expected = self.strip_none(expected).0;
					match self.s.types.kind(expected) {
						TypeKind::Task(result, _) => Some(result),
						_ => None,
					}
				});
				// the places its effects change: the task changes them (A2)
				let outer = self.tasks.collected.replace(Vec::new());
				let result = self.check(value, expected_result);
				let collected = std::mem::replace(&mut self.tasks.collected, outer);
				if let (Some(outer), Some(inner)) = (&mut self.tasks.collected, &collected) {
					outer.extend(inner.iter().copied());
				}
				self.check_worker_start(n, operand);
				self.keep_started_parameters(operand);
				let errors = self
					.tasks
					.start_errors
					.get(&operand)
					.copied()
					.unwrap_or(TypeId::NEVER);
				if detached && errors != TypeId::NEVER {
					self.report_detached_throws(n, errors);
				}
				let info = StartInfo {
					detached,
					block: None,
					captures: Vec::new(),
					copies: Vec::new(),
					scope: (!detached).then_some(self.body.scope),
				};
				self.a.starts.insert(n, info);
				self.start_task_borrows(n, operand, detached, collected.unwrap_or_default());
				self.memo(n, |w| {
					if w.s.types.is_recovering(result) {
						return TypeId::UNKNOWN;
					}
					if let Some(&present) = w.a.optional_results.get(&operand) {
						let task = w.task_type(present, errors);
						w.s.types.optional(task)
					} else {
						w.task_type(result, errors)
					}
				})
			}
			_ => {
				let ty = self.check(value, None);
				self.memo(n, |w| {
					if !w.s.types.is_recovering(ty) {
						let diagnostic = w.diagnostic(
							&E_TYPE_1,
							n,
							"`start` takes a call, ex: `start load(url)`, or a block: `start do { … }`",
						);
						w.report(diagnostic);
					}
					TypeId::UNKNOWN
				})
			}
		}
	}

	/// `Task(result) throws errors`.
	pub(crate) fn task_type(&mut self, result: TypeId, errors: TypeId) -> TypeId {
		self.s.types.intern(TypeKind::Task(result, errors))
	}

	/// `CONC016`: a detached task that may throw.
	fn report_detached_throws(&mut self, n: NodeId, errors: TypeId) {
		if self.s.types.is_recovering(errors) || !self.reported_once.insert((n, CONC016.id)) {
			return;
		}
		let message = format!(
			"this task is detached (it isn't kept), so nobody awaits it, and it can fail with `{}`: handle its errors with `catch` inside, or keep the task and await it",
			self.display(errors)
		);
		let diagnostic = self.diagnostic(&CONC016, n, message);
		self.report(diagnostic);
	}

	/// The errors of a call that is started belong to its task: whether
	/// `n` is one (they are kept for the task's type).
	pub(crate) fn task_absorbs(&mut self, n: NodeId, errors: TypeId) -> bool {
		let Some(current) = self.tasks.start_errors.get(&n).copied() else {
			return false;
		};
		let joined = if current == TypeId::NEVER {
			errors
		} else {
			self.s.types.union(&[current, errors])
		};
		self.tasks.start_errors.insert(n, joined);
		true
	}

	/// `start do { … }`: an async context walked like a closure (it runs
	/// later): it sees the facts of its creation; detached, it copies what it
	/// captures (`REF021` on a write).
	fn check_start_do(
		&mut self,
		n: NodeId,
		node: NodeId,
		body: NodeId,
		detached: bool,
		expected: Option<TypeId>,
	) -> TypeId {
		let parent = self.body.scope;
		let scope = self
			.a
			.symbols
			.scope_for(body, Some(parent), ScopeKind::Function);
		let inner = BodyCx {
			scope: parent,
			flow: self.body.flow.fork(),
			functions: Vec::new(),
			loops: Vec::new(),
			flow_buffers: std::mem::take(&mut self.body.flow_buffers),
			requirements: std::mem::take(&mut self.body.requirements),
			handlers: Vec::new(),
			inside_loop: self.body.inside_loop || !self.body.loops.is_empty(),
			provides: self.body.provides.clone(),
			value_changes: Vec::new(),
			unevaluated: false,
			optional_arguments: self.body.optional_arguments,
		};
		let saved = std::mem::replace(&mut self.body, inner);
		self.body.functions.push(FnCx {
			infer_returns: true,
			is_async: true,
			unsupported_at_start: self.unsupported_seen,
			..FnCx::new(node, None, TypeId::UNSET, scope)
		});
		let expected_result = expected.and_then(|expected| match self.s.types.kind(expected) {
			TypeKind::Task(result, _) => Some(result),
			_ => None,
		});
		let provided_before = self.tasks.provided_calls;
		let value = if detached {
			self.check_stmt(body);
			TypeId::VOID
		} else {
			self.check_block_value(body, expected_result).0
		};
		let provided = self.tasks.provided_calls != provided_before;
		let cx = self.body.functions.pop();
		let inner = std::mem::replace(&mut self.body, saved);
		self.body.flow_buffers = inner.flow_buffers;
		self.body.requirements = inner.requirements;
		let Some(cx) = cx else {
			return TypeId::UNKNOWN;
		};
		self.finish_captures(&cx, node, None);
		// its effects on what it captures happen at the start (effects.rs)
		let outer = self.tasks.collected.replace(Vec::new());
		self.finish_effects(&cx, None);
		self.apply_closure_effects(node, n);
		let writes = std::mem::replace(&mut self.tasks.collected, outer).unwrap_or_default();
		if let Some(outer) = &mut self.tasks.collected {
			outer.extend(writes.iter().copied());
		}
		let throws = cx.throws;
		let returned = cx.returned;
		let captures = cx.captures.clone();
		self.note_read_later(&captures, None);
		self.finish_function_async(&cx, node, None, Mode::Started);
		if detached {
			// it outlives the statement: it copies what it captures (A12)
			self.escape_closure(node, n);
			if throws != TypeId::NEVER {
				self.report_detached_throws(n, throws);
			}
		}
		self.a.starts.insert(
			n,
			StartInfo {
				detached,
				block: Some(body),
				captures,
				copies: Vec::new(),
				scope: (!detached).then_some(parent),
			},
		);
		self.start_do_borrows(n, &cx, writes, detached, provided);
		self.memo(n, |w| {
			let result = if returned == TypeId::NEVER {
				value
			} else if value == TypeId::VOID || value == TypeId::NEVER {
				returned
			} else {
				w.s.types.join(value, returned)
			};
			let result = if result == TypeId::NEVER && value == TypeId::VOID {
				TypeId::VOID
			} else {
				w.s.types.widen(result)
			};
			// the block's frame ends before its task gives the result
			w.iterator_leaves_frame(n, result, "returned from a started block");
			w.task_type(result, throws)
		})
	}

	// ── calls ─────────────────────────────────────────────────────────────

	/// After a call is checked: its contribution to the summary of the code
	/// around it, and `CONC010` for a blocking call of a primitive or of
	/// another file's function that can't block on the target.
	pub(super) fn after_call(&mut self, n: NodeId, callee: NodeId) {
		if self
			.a
			.has_flags(n, crate::analysis::NodeFlags::GENERIC_APPLICATION)
		{
			return;
		}
		if self.builtin_path(n, callee) == Some("Pointer#write")
			&& let Some(crate::analysis::Argument::Given(value)) =
				self.a.calls.get(&n).and_then(|call| call.arguments.first())
		{
			self.note_copy_site(*value);
		}
		let mode = self.tasks.modes.get(&n).copied().unwrap_or(Mode::Blocking);
		let target = self.call_target(n, callee);
		if mode != Mode::Started {
			self.borrow_call_result(n, &target, mode == Mode::Awaited);
			// (a call that may not run ends nothing: `stopper?.finish(task)`)
			let skipped = self.body.optional_arguments > 0 || self.is_optional_chain(callee);
			let ending = match skipped {
				true => Vec::new(),
				false => self.ending_arguments(n, &target),
			};
			for value in ending {
				let certain = self.certain_tasks(value);
				if !certain.is_empty() {
					self.end_tasks(&certain);
					self.tasks.ending.insert(value);
				}
			}
		}
		// the writes of this call and of its arguments (a callback's, at its
		// creation); a call around it keeps the others for its own task
		let mut written = std::mem::take(&mut self.tasks.written);
		if written.iter().any(|&(node, _)| !self.within(node, n))
			&& std::iter::successors(self.parent(n), |&node| self.parent(node))
				.any(|node| matches!(self.view(node), View::Call { .. }))
		{
			(written, self.tasks.written) =
				(written.into_iter()).partition(|&(node, _)| self.within(node, n));
		}
		self.keep_module_task(n, callee, &written);
		let kept = self.interface_parameters(&target).is_none();
		self.hold_given_tasks(n, if mode == Mode::Started { &[] } else { &written }, kept);
		// `task.cancel()` (A11): the roots of the places it reaches (`worker`'s)
		if let View::Access {
			target: receiver, ..
		}
		| View::OptionalAccess {
			target: receiver, ..
		} = self.view(self.strip_groups(callee))
			&& self.builtin_path(n, callee) == Some("Task#cancel")
			&& self.root_symbol(receiver).is_some()
		{
			for place in self.places_of(receiver) {
				if let Some(root) = self.place_symbol(place) {
					self.note_cancelled(root);
				}
			}
			self.end_tasks(&self.certain_tasks(receiver));
		}
		// Only the Task-consuming parameter contract transfers ownership.
		// Resource and aggregate parameters borrow, including unique owners.
		if let Some(CallInfo {
			callee: crate::analysis::Callee::Function(_) | crate::analysis::Callee::Value,
			arguments,
		}) = self.a.calls.get(&n).cloned()
		{
			// (the receiver of a method, `worker.squares(…)`, is not given)
			let receiver = match self.view(self.strip_groups(callee)) {
				View::Access { target, .. } => Some(self.strip_groups(target)),
				_ => None,
			};
			// (a variadic parameter's items too, but a spread, which copies them)
			let given: Vec<NodeId> = (arguments.iter())
				.flat_map(|argument| match argument {
					Argument::Given(value) => std::slice::from_ref(value),
					Argument::Variadic(values) => values.as_slice(),
					_ => &[],
				})
				.copied()
				.filter(|&value| {
					Some(self.strip_groups(value)) != receiver
						&& !matches!(self.view(value), View::Spread(_))
						&& self.s.types.consumes_parameter(self.a.type_of(value))
				})
				.collect();
			self.move_arguments(n, &given, &arguments);
		}
		// the functions it runs read after it took its arguments (moves.rs)
		self.refuse_reads_after_taking(n);
		// `pool.submit(task)`: the task is stored until a worker is free, so it
		// escapes, and its captures are copies (concurrency.md)
		if self.builtin_path(n, callee) == Some("WorkerPool#submit")
			&& let Some(CallInfo { arguments, .. }) = self.a.calls.get(&n).cloned()
		{
			for argument in arguments {
				if let Argument::Given(value) = argument {
					self.escape(value, n);
					// it runs on a worker's thread: the rules of worker code
					self.check_submitted_work(value);
				}
			}
			// it starts a task (A6)
			let acc = &mut self.acc().own;
			acc.starts = true;
			if acc.reason.is_none() {
				acc.reason = Some("submits a task to a worker pool".to_string());
			}
		}
		// `worker.stop()` while a started call is pending (CONC019)
		if self.builtin_path(n, callee) == Some("Worker#stop") {
			self.check_worker_stop(n, callee);
		}
		let current = self.current_target();
		match target {
			Target::Primitive(name, blocking) => {
				// a blocking call: whether it may block depends on the target
				self.a.reads_target |= mode == Mode::Blocking && !blocking.is_all();
				let acc = &mut self.acc().own;
				if mode == Mode::Awaited {
					acc.suspends = true;
					if acc.reason.is_none() {
						acc.reason = Some(format!("awaits `{name}`"));
					}
				}
				block(acc, blocking, || primitive_chain(name, blocking));
				if mode == Mode::Blocking && !blocking.contains(current) {
					self.report_blocking_primitive(n, callee, name);
				}
			}
			Target::Worker => {
				let acc = &mut self.acc().own;
				if mode == Mode::Awaited {
					acc.suspends = true;
					if acc.reason.is_none() {
						acc.reason = Some("awaits a worker".to_string());
					}
				}
				block(acc, TargetSet::NATIVE, || {
					primitive_chain("a worker call", TargetSet::NATIVE)
				});
				// workers of JavaScript are awaited (J2): a blocking call
				// needs a thread of `native`
				self.a.reads_target |= mode == Mode::Blocking;
				if mode == Mode::Blocking
					&& !TargetSet::NATIVE.contains(current)
					&& builtins::concurrency::has_workers(self.s.target())
				{
					self.report_blocking_primitive(n, callee, "worker");
				}
			}
			Target::Local(key, name) => {
				let parameters = self.async_parameters(self.s.module_id(self.file), key);
				let key = if parameters.is_empty() {
					key
				} else {
					let edge = self.async_call(n, AsyncCallee::Local(key), &parameters);
					self.tasks.calls.insert(n, edge);
					n
				};
				self.acc().deps.push((key, mode, name.clone()));
				if mode == Mode::Blocking {
					self.tasks.blocking_calls.push((n, key, name));
				}
			}
			Target::External(Some(summary), _, name, _) if summary.methods.is_empty() => {
				self.a.reads_target |= mode == Mode::Blocking && !summary.blocking.is_all();
				merge(&mut self.acc().own, &summary, mode, &name, true);
				if mode == Mode::Blocking && !summary.blocking.contains(current) {
					self.report_blocking_call(n, &name, &summary);
				}
			}
			Target::External(Some(summary), parameters, name, _) => {
				let edge = self.async_call(n, AsyncCallee::External(summary), &parameters);
				self.tasks.calls.insert(n, edge);
				self.acc().deps.push((n, mode, name.clone()));
				if mode == Mode::Blocking {
					self.tasks.blocking_calls.push((n, n, name));
				}
			}
			Target::Method(method) => {
				let acc = &mut self.acc().own;
				if !acc.methods.contains(&method) {
					acc.methods.push(method);
					acc.methods.sort_unstable();
				}
				if mode == Mode::Awaited {
					acc.suspends = true;
				}
			}
			Target::AsyncValue if mode == Mode::Awaited => {
				let acc = &mut self.acc().own;
				acc.suspends = true;
				if acc.reason.is_none() {
					acc.reason = Some("awaits an async function value".to_string());
				}
			}
			_ => {}
		}
	}

	/// The path of the built-in a call calls, if any.
	pub(super) fn builtin_path(&self, n: NodeId, callee: NodeId) -> Option<&'static str> {
		if let Some(CallInfo {
			callee: Callee::Builtin(id),
			..
		}) = self.a.calls.get(&n)
		{
			return Some(builtins::get(*id).path);
		}
		let callee = self.strip_groups(callee);
		let node = match self.view(callee) {
			View::Access { members, .. } => members.last()?,
			_ => callee,
		};
		match self.a.resolution(node) {
			Resolution::Builtin(id) => Some(builtins::get(id).path),
			_ => None,
		}
	}

	fn optional_callable_type(&self, callee: NodeId) -> TypeId {
		let callee = self.strip_groups(callee);
		self.a
			.optional_results
			.get(&callee)
			.copied()
			.unwrap_or_else(|| self.type_of(callee))
	}

	/// What a call calls, for the summaries.
	fn call_target(&mut self, n: NodeId, callee: NodeId) -> Target {
		if let Some(path) = self.builtin_path(n, callee) {
			return match primitive(path) {
				Some((name, blocking)) => Target::Primitive(name, blocking),
				None => Target::Plain,
			};
		}
		let mut callee = self.strip_groups(callee);
		while let View::Call { callee: inner, .. } = self.view(callee) {
			if !self
				.a
				.has_flags(callee, crate::analysis::NodeFlags::GENERIC_APPLICATION)
			{
				break;
			}
			callee = self.strip_groups(inner);
		}
		if let View::Access { target, members } | View::OptionalAccess { target, members } =
			self.view(callee)
			&& let Some(member) = members.last()
			&& let Resolution::Field(shape, index) = self.a.resolution(member)
		{
			let field = self.s.types.shape_fields(shape)[index as usize];
			let receiver = members
				.len()
				.checked_sub(2)
				.and_then(|index| members.get(index))
				.unwrap_or(target);
			if field.flags.contains(FieldFlags::METHOD)
				&& let TypeKind::Param(param) = self.s.types.kind(
					self.a
						.optional_receivers
						.get(&member)
						.copied()
						.unwrap_or_else(|| self.type_of(receiver)),
				) {
				return Target::Method(AsyncMethod::new(&self.s.types, param, field.name));
			}
		}
		// a method of a worker: it waits for the worker's thread
		if let View::Access { target, members } | View::OptionalAccess { target, members } =
			self.view(callee)
			&& let Some(member) = members.last()
			&& matches!(
				self.s.types.kind(
					self.a
						.optional_receivers
						.get(&member)
						.copied()
						.unwrap_or_else(|| {
							members
								.len()
								.checked_sub(2)
								.and_then(|index| members.get(index))
								.map_or_else(|| self.type_of(target), |node| self.type_of(node))
						})
				),
				TypeKind::Sync(SyncKind::Worker, _)
			) {
			return Target::Worker;
		}
		let name = self.tree.text(callee.index()).to_string();
		if let Some(&CallInfo {
			callee: Callee::Function(declaration),
			..
		}) = self.a.calls.get(&n)
			&& let Some(info) = self.a.functions.get(&declaration)
		{
			return Target::Local(info.lambda, self.function_label_of(info.symbol, &name));
		}
		let node = match self.view(callee) {
			View::Access { members, .. } | View::OptionalAccess { members, .. } => {
				members.last().unwrap_or(callee)
			}
			_ => callee,
		};
		let resolution = match self.a.resolution(node) {
			Resolution::Local(symbol) => {
				if let Some(declaration) = self.direct_function(symbol)
					&& let Some(info) = self.a.functions.get(&declaration)
				{
					return Target::Local(info.lambda, self.function_label_of(info.symbol, &name));
				}
				self.external_resolution(symbol)
					.unwrap_or(Resolution::Local(symbol))
			}
			other => other,
		};
		if let Resolution::External(_) = resolution {
			let declaration = self.s.external_node(resolution);
			let summary = declaration.and_then(|(module, decl)| {
				self.s
					.interface(module)?
					.async_summaries
					.get(&decl)
					.cloned()
			});
			let parameters = declaration
				.map(|(module, decl)| self.async_parameters(module, decl))
				.unwrap_or_default();
			return Target::External(summary, parameters, name, declaration);
		}
		let callee_ty = self.optional_callable_type(callee);
		match self.signature_of(callee_ty) {
			Some(sig) if sig.is_async => Target::AsyncValue,
			_ => Target::Plain,
		}
	}

	/// A function's name for chains and messages.
	fn function_label_of(&self, symbol: Option<SymbolId>, fallback: &str) -> String {
		match symbol {
			Some(symbol) => self
				.s
				.types
				.syms
				.resolve(self.a.symbols.symbol(symbol).name)
				.to_string(),
			None => fallback.to_string(),
		}
	}

	/// `CONC010` for a blocking call of a primitive that can't block here.
	fn report_blocking_primitive(&mut self, n: NodeId, callee: NodeId, name: &'static str) {
		if !self.body.flow.reachable || !self.reported_once.insert((n, CONC010.id)) {
			return;
		}
		let target = self.s.target().to_string();
		// a primitive missing on the target is `AN004` already (std_library.rs)
		if builtins::std_library::missing_on(self.builtin_path(n, callee).unwrap_or(""))
			.contains(&target.as_str())
		{
			return;
		}
		let short = name.rsplit('.').next().unwrap_or(name);
		let instead = match short {
			"lock" => "`await`, `tryLock()`",
			"send" => "`await`, `trySend(value)`",
			"receive" => "`await`, `tryReceive()`",
			_ => "`await`",
		};
		let message = if name == "worker" {
			format!(
				"a worker's method can't be called blocking on target `{target}`: its call waits for the worker's thread, which only threads of `native` can do; use `await` or `start`"
			)
		} else if name == "WorkerPool.submit" {
			format!(
				"`submit` can't be called blocking on target `{target}`: it waits while the pool's queue is full (`maxQueueSize`); await it, `await pool.submit(…)`, which gives the task of the work"
			)
		} else if name.starts_with("Tcp") {
			format!(
				"`{name}` can't be called blocking on target `{target}`: sockets can only be awaited there; use {instead}, or branch with `@if target`"
			)
		} else if name.starts_with("File.") || name == "sleep" {
			format!(
				"`{name}` can't be called blocking on target `{target}`: it can only be awaited there; use {instead}, or branch with `@if target`"
			)
		} else {
			format!(
				"`{short}` can't be called blocking on target `{target}`: it waits, which only threads of `native` can do; use {instead}, or branch with `@if target`"
			)
		};
		let at = match self.view(self.strip_groups(callee)) {
			View::Access { members, .. } => members.last().unwrap_or(n),
			_ => n,
		};
		let diagnostic = self.diagnostic(&CONC010, at, message);
		self.report(diagnostic);
	}

	/// `CONC010` for a blocking call of a function that can't block on the
	/// target, with the call chain.
	fn report_blocking_call(&mut self, n: NodeId, name: &str, summary: &AsyncSummary) {
		if !self.reported_once.insert((n, CONC010.id)) {
			return;
		}
		let target = self.s.target().to_string();
		let current = TargetSet::named(&target);
		let chain = match summary.chain(current) {
			Some(chain) => format!("{name} → {chain}"),
			None => name.to_string(),
		};
		let message = format!(
			"`{name}` can't be called blocking on target `{target}`: {chain}; use `await {name}(…)` or `start {name}(…)`"
		);
		let diagnostic = self.diagnostic(&CONC010, n, message);
		self.report(diagnostic);
	}

	// ── functions ─────────────────────────────────────────────────────────

	/// Whether a function or lambda being declared is `async`: written, or
	/// (a lambda) its expected function type is. `FN063` for `async` written
	/// on a lambda whose expected type isn't.
	pub(super) fn lambda_is_async(
		&mut self,
		lambda: NodeId,
		written: bool,
		declared: bool,
		expected: Option<crate::types::FnSig>,
	) -> bool {
		if declared {
			return true;
		}
		let expected_async = expected.is_some_and(|sig| sig.is_async);
		if written && expected.is_some() && !expected_async {
			if self.reported_once.insert((lambda, FN063.id)) {
				let diagnostic = self.diagnostic(
					&FN063,
					lambda,
					"this function is `async`, but the function type expected here isn't: a call through it would have to block; remove `async`, or make the type `async`",
				);
				self.report(diagnostic);
			}
			// reported once: the lambda is typed as expected
			return false;
		}
		written || expected_async
	}

	/// A function or lambda whose body was walked: its contribution is kept
	/// for [`Walker::finish_tasks`]; a lambda's is part of the code that
	/// creates it (it runs during the call it is given to).
	pub(super) fn finish_function_async(
		&mut self,
		cx: &FnCx,
		lambda: NodeId,
		declaration: Option<NodeId>,
		mode: Mode,
	) {
		self.tasks.walked.insert(
			lambda,
			Walked {
				is_async: cx.is_async,
				acc: cx.async_acc.clone(),
			},
		);
		if declaration.is_none() && (mode == Mode::Started || !cx.is_async) {
			let name = if mode == Mode::Started {
				"start do".to_string()
			} else {
				"a function".to_string()
			};
			self.acc().deps.push((lambda, mode, name));
		}
	}

	/// A test body: an async context, part of the file's top level for the
	/// detection (A6).
	pub(super) fn finish_test_async(&mut self, cx: &FnCx, test: NodeId) {
		self.tasks.walked.insert(
			test,
			Walked {
				is_async: true,
				acc: cx.async_acc.clone(),
			},
		);
		self.tasks
			.top
			.deps
			.push((test, Mode::Awaited, "a test".to_string()));
	}

	/// `FN084`: an `async` function given where a function type without
	/// `async` is expected (a call through it would have to block).
	pub(crate) fn async_mismatch(&mut self, n: NodeId, actual: TypeId, target: TypeId) -> bool {
		let (Some(actual_sig), Some(target_sig)) =
			(self.signature_of(actual), self.signature_of(target))
		else {
			return false;
		};
		if !actual_sig.is_async || target_sig.is_async {
			return false;
		}
		let message = format!(
			"an `async` function doesn't fit `{}`, which isn't `async`: a call through it would have to block, which the caller didn't ask for; make the type `async`",
			self.display(target)
		);
		let diagnostic = self.diagnostic(&FN084, n, message);
		self.report_flow(diagnostic);
		true
	}

	// ── Task ──────────────────────────────────────────────────────────────

	/// `Task(T)` in a type (`Task(T) throws E` with `errors`).
	pub(super) fn task_type_expr(
		&mut self,
		n: NodeId,
		callee: NodeId,
		arguments: NodeList<'_>,
		errors: TypeId,
	) -> TypeId {
		self.set_flag(callee, crate::analysis::NodeFlags::TYPE_EXPR);
		let items: Vec<NodeId> = arguments.iter().collect();
		let result = match items.as_slice() {
			[item] => Some(self.check_type_expr(*item)),
			_ => None,
		};
		self.memo(n, |w| {
			let Some(result) = result else {
				let diagnostic = w.diagnostic(
					&crate::diagnostics::codes::types::TY003,
					n,
					"`Task` takes the type of its result, ex: `Task<Integer>`, `Task<Response> throws HttpError`",
				);
				w.report(diagnostic);
				return TypeId::UNKNOWN;
			};
			if w.s.types.is_recovering(result) || w.s.types.is_recovering(errors) {
				return TypeId::UNKNOWN;
			}
			w.task_type(result, errors)
		})
	}

	/// `Task.all(tasks)`, `Task.any(tasks)`, `Task.settled(tasks)`,
	/// `Task.yield()`: `None` when the callee isn't one of them.
	pub(super) fn check_task_call(
		&mut self,
		n: NodeId,
		callee: NodeId,
		arguments: NodeList<'_>,
	) -> Option<TypeId> {
		let callee = self.strip_groups(callee);
		let tree = std::sync::Arc::clone(&self.tree);
		let View::Access { target, members } = crate::syntax::view(&tree, callee) else {
			return None;
		};
		let target = self.strip_groups(target);
		let View::Name(name) = crate::syntax::view(&tree, target) else {
			return None;
		};
		if tree.name(name) != "Task" || members.len() != 1 || self.is_declared(name) {
			return None;
		}
		let member = members.first()?;
		let View::Name(member_name) = self.view(member) else {
			return None;
		};
		let text = self.tree.name(member_name).to_string();
		let path = format!("Task.{text}");
		let builtin = builtins::by_path(&path)?;
		if let Some(task) = builtins::lookup("Task") {
			self.set_resolution(target, Resolution::Builtin(task));
		}
		self.set_type(target, TypeId::VOID);
		self.set_resolution(member, Resolution::Builtin(builtin));
		let values: Vec<NodeId> = arguments.iter().collect();
		if text == "yield" {
			for &value in &values {
				self.check(value, None);
			}
			let ty = self.memo(n, |w| {
				if !values.is_empty() {
					let diagnostic = w.diagnostic(&E_TYPE_1, n, "`Task.yield()` takes no argument");
					w.report(diagnostic);
				}
				w.a.calls.insert(
					n,
					CallInfo {
						callee: Callee::Builtin(builtin),
						arguments: Vec::new(),
					},
				);
				TypeId::VOID
			});
			self.set_type(callee, TypeId::UNKNOWN);
			return Some(ty);
		}
		let [value] = values.as_slice() else {
			for &value in &values {
				self.check(value, None);
			}
			return Some(self.memo(n, |w| {
				let message =
					format!("`Task.{text}` takes one array of tasks, ex: `Task.{text}(tasks)`");
				let diagnostic = w.diagnostic(&E_TYPE_1, n, message);
				w.report(diagnostic);
				TypeId::UNKNOWN
			}));
		};
		let value = *value;
		let ty = self.check(value, None);
		// the tasks are moved into the combinator, like an argument a
		// function consumes (foreign.rs): so are their borrows
		self.move_handles(&[value]);
		let starts = self.task_starts(value);
		self.tasks.groups.insert(n, starts);
		self.set_type(callee, TypeId::UNKNOWN);
		Some(self.memo(n, |w| {
			w.a.calls.insert(
				n,
				CallInfo {
					callee: Callee::Builtin(builtin),
					arguments: vec![Argument::Given(value)],
				},
			);
			if w.s.types.is_recovering(ty) {
				return TypeId::UNKNOWN;
			}
			let item = match w.s.types.kind(ty) {
				TypeKind::Collection(CollKind::Array | CollKind::GrowingArray, item, _) => item,
				_ => TypeId::UNKNOWN,
			};
			let (result, errors) = match w.s.types.kind(item) {
				TypeKind::Task(result, errors) => (result, errors),
				TypeKind::Never => (TypeId::NEVER, TypeId::NEVER),
				_ => {
					if !w.s.types.is_recovering(item) {
						let message = format!(
							"`Task.{text}` takes an array of tasks, not a `{}`",
							w.display(ty)
						);
						let diagnostic = w.diagnostic(&E_TYPE_1, value, message);
						w.report(diagnostic);
					}
					return TypeId::UNKNOWN;
				}
			};
			match text.as_str() {
				"all" => {
					let array = w.s.types.array(result);
					w.task_type(array, errors)
				}
				"any" => w.task_type(result, errors),
				_ => {
					let outcome = if errors == TypeId::NEVER {
						result
					} else {
						w.s.types.union(&[result, errors])
					};
					let array = w.s.types.array(outcome);
					w.task_type(array, TypeId::NEVER)
				}
			}
		}))
	}

	// ── the end of the file ───────────────────────────────────────────────

	/// `Analysis::reached_functions` of `root`, which captures `captures`.
	fn reached_functions(&self, root: NodeId, captures: &[SymbolId]) -> Vec<NodeId> {
		let escapes = |node| {
			(self.a.function(node)).is_some_and(|info| self.a.escapes.contains(&info.lambda))
		};
		let (mut found, mut pending) = (Vec::new(), vec![root]);
		while let Some(node) = pending.pop() {
			// an escaping function nested in it reaches its own
			if node == root || !escapes(node) {
				pending.extend(crate::syntax::children(&self.tree, node));
			}
			let Resolution::Local(symbol) = self.a.resolution(node) else {
				continue;
			};
			let declaration = self.a.symbols.symbol(symbol).decl_node;
			let span = self.span(declaration);
			if (self.a.function(declaration)).is_some_and(|info| {
				!escapes(declaration)
					&& info
						.captures
						.iter()
						.any(|capture| captures.contains(capture))
			}) && [root].iter().chain(&found).all(|&outer| {
				let outer = self.span(outer);
				outer.end <= span.start || span.end <= outer.start
			}) {
				found.push(declaration);
				pending.push(declaration);
			}
		}
		found
	}

	/// Settles the summaries of the file's functions (a fixpoint over the
	/// calls between them, for recursive cycles), records them, reports
	/// the blocking calls they make impossible (`CONC010`) and publishes
	/// them in the interface.
	pub(super) fn finish_tasks(&mut self, root: NodeId) {
		let top_async = matches!(self.s.role(self.file), FileRole::Program | FileRole::Test);
		let mut walked = std::mem::take(&mut self.tasks.walked);
		walked.insert(
			root,
			Walked {
				is_async: top_async,
				acc: std::mem::take(&mut self.tasks.top),
			},
		);
		for &call in self.tasks.calls.keys() {
			walked.entry(call).or_insert_with(|| Walked {
				is_async: true,
				acc: Acc::new(),
			});
		}
		let mut keys: Vec<NodeId> = walked.keys().copied().collect();
		keys.sort_unstable();
		let mut settled: FxHashMap<NodeId, AsyncSummary> = keys
			.iter()
			.map(|&key| {
				let entry = &walked[&key];
				let mut own = entry.acc.own.clone();
				own.suspends &= entry.is_async;
				(key, own)
			})
			.collect();
		loop {
			let mut changed = false;
			for &key in &keys {
				let entry = &walked[&key];
				let mut summary = match self.tasks.calls.get(&key) {
					Some(call) => self.async_instance(call, &settled),
					None => entry.acc.own.clone(),
				};
				summary.suspends &= entry.is_async;
				for (dep, mode, name) in &entry.acc.deps {
					if let Some(dep) = settled.get(dep) {
						merge(&mut summary, dep, *mode, name, entry.is_async);
					}
				}
				let before = &settled[&key];
				if (
					before.suspends,
					before.starts,
					before.blocking,
					&before.methods,
				) != (
					summary.suspends,
					summary.starts,
					summary.blocking,
					&summary.methods,
				) {
					changed = true;
				}
				settled.insert(key, summary);
			}
			if !changed {
				break;
			}
		}
		// the tables: by lambda and by declaration
		let mut by_declaration: Vec<(NodeId, NodeId)> = self
			.a
			.functions
			.iter()
			.filter_map(|(&key, info)| (key != info.lambda).then_some((key, info.lambda)))
			.collect();
		by_declaration.sort_unstable();
		for (&key, summary) in &settled {
			self.a.async_summaries.insert(key, summary.clone());
		}
		for &(declaration, lambda) in &by_declaration {
			if let Some(summary) = settled.get(&lambda) {
				self.a.async_summaries.insert(declaration, summary.clone());
			}
		}
		// the copies of the detached tasks: moved at their last use (A12)
		let flags: Vec<(NodeId, Vec<(NodeId, bool)>)> = self
			.a
			.starts
			.iter()
			.map(|(&start, info)| {
				let copies = info
					.copies
					.iter()
					.map(|&(node, _)| {
						(
							node,
							self.a.has_flags(node, crate::analysis::NodeFlags::MOVE),
						)
					})
					.collect();
				(start, copies)
			})
			.collect();
		for (start, copies) in flags {
			if let Some(info) = self.a.starts.get_mut(&start) {
				info.copies = copies;
			}
		}
		// the local functions reading what they copy (`Analysis::reached_functions`)
		let blocks = (self.a.starts.values()).filter(|info| info.detached);
		let blocks = blocks.filter_map(|info| Some((info.block?, info.captures.clone())));
		let bodies = (self.a.escapes.iter()).filter_map(|lambda| self.a.function(*lambda));
		let bodies = bodies.map(|info| (info.body, info.captures.clone()));
		let roots: Vec<_> = blocks
			.chain(bodies)
			.filter(|(_, captures)| !captures.is_empty())
			.collect();
		for (root, captures) in roots {
			let functions = self.reached_functions(root, &captures);
			if !functions.is_empty() {
				self.a.reached_functions.insert(root, functions);
			}
		}
		// the awaits of this file's functions: whether they suspend
		for (node, key) in std::mem::take(&mut self.tasks.awaited_calls) {
			let suspends = settled.get(&key).is_some_and(|summary| summary.suspends);
			if let Some(info) = self.a.awaits.get_mut(&node) {
				info.suspends = suspends;
			}
		}
		// the blocking calls they make impossible on the target
		let current = self.current_target();
		for (call, key, name) in std::mem::take(&mut self.tasks.blocking_calls) {
			// a call that can't block everywhere: its check depends on the target
			if settled
				.get(&key)
				.is_some_and(|summary| !summary.blocking.is_all())
			{
				self.a.reads_target = true;
			}
			if let Some(summary) = settled.get(&key)
				&& !summary.blocking.contains(current)
			{
				let summary = summary.clone();
				self.report_blocking_call(call, &name, &summary);
			}
		}
		// the interface: the declarations, and the top level
		let mut published: FxHashMap<NodeId, AsyncSummary> = by_declaration
			.iter()
			.filter_map(|&(declaration, lambda)| Some((declaration, settled.get(&lambda)?.clone())))
			.collect();
		if let Some(top) = settled.get(&root) {
			published.insert(TOP_LEVEL, top.clone());
		}
		self.s.source_file_mut(self.file).interface.async_summaries = published;
		self.tasks.walked = walked;
	}
}

/// The chain text of a primitive that can't block everywhere.
fn primitive_chain(name: &str, blocking: TargetSet) -> String {
	let targets = blocking
		.names()
		.iter()
		.map(|name| format!("`{name}`"))
		.collect::<Vec<_>>()
		.join(", ");
	if blocking.is_empty() {
		format!("{name} (async only)")
	} else {
		format!("{name} (blocking only on {targets})")
	}
}

// ── the program's mode (A5–A7) ───────────────────────────────────────────

impl crate::Session {
	/// The transitive summary of a program's entry (A6): the top level of a
	/// standalone file or a script and its exported function, the exported
	/// function of the application's entry file, and with `tests` the test
	/// bodies of the test files. With the name of what it summarizes.
	fn entry_summary(
		&self,
		program: &crate::modules::Program,
		tests: bool,
	) -> (AsyncSummary, String) {
		let mut summary = AsyncSummary::default();
		let mut name = "the program".to_string();
		let mut parts: Vec<(crate::ids::FileId, NodeId)> = Vec::new();
		if let Some(entry) = program.entry {
			let interface = &self.source_file(entry).interface;
			if self.role(entry) == FileRole::Program {
				parts.push((entry, TOP_LEVEL));
				name = self.display_path(entry);
			}
			if let Some(export) = &interface.export {
				parts.push((entry, export.decl));
				name = "main".to_string();
			}
		}
		if tests {
			parts.extend(program.tests.iter().map(|&file| (file, TOP_LEVEL)));
			name = "a test".to_string();
		}
		for (file, key) in parts {
			if let Some(part) = self.source_file(file).interface.async_summaries.get(&key) {
				if summary.reason.is_none() && (part.starts || part.suspends) {
					summary.reason.clone_from(&part.reason);
				}
				merge(&mut summary, part, Mode::Awaited, &name, true);
			}
		}
		(summary, name)
	}

	/// Resolves whether a program runs in asynchronous mode (A5–A7):
	/// `configured` (`--asynchronous`, then `build.asynchronous`), or the
	/// detection of A6: the entry's transitive summary starts a task or may
	/// suspend. With `tests`, the test bodies count (`fa test`). Sets
	/// `Program::asynchronous` and its reason; forced off, a program that
	/// starts tasks gets `WCONC001`, and one whose entry can't block on the
	/// target `CONC010`, on its entry file.
	pub fn configure_asynchronous(
		&mut self,
		program: &mut crate::modules::Program,
		configured: Option<bool>,
		tests: bool,
	) {
		let (summary, name) = self.entry_summary(program, tests);
		let detected = summary.starts || summary.suspends;
		let why = summary
			.reason
			.clone()
			.unwrap_or_else(|| "starts a task".to_string());
		program.asynchronous = configured.unwrap_or(detected);
		program.asynchronous_reason = match configured {
			Some(true) => "on: `build.asynchronous` or `--asynchronous` is `true`".to_string(),
			Some(false) => "off: `build.asynchronous` or `--asynchronous` is `false`".to_string(),
			None if detected => format!("on: {name} {why}"),
			None => format!("off: {name} starts no task and never waits"),
		};
		if configured != Some(false) {
			return;
		}
		let Some(entry) = program.entry.or_else(|| program.tests.first().copied()) else {
			return;
		};
		let location = crate::diagnostics::Location {
			file: entry,
			span: crate::diagnostics::SourceSpan::new(0, 0),
		};
		if summary.starts {
			let diagnostic = crate::diagnostics::Diagnostic::new(
				&crate::diagnostics::codes::advanced::WCONC001,
				location,
				format!(
					"asynchronous mode is off, and {name} starts tasks: tasks run to their end when they are started, so the output order may change"
				),
			);
			self.push_diagnostic(entry, diagnostic);
		}
		let target = TargetSet::named(self.target());
		if !target.is_empty() && !summary.blocking.contains(target) {
			let chain = summary
				.chain(target)
				.unwrap_or("a primitive that only waits");
			let diagnostic = crate::diagnostics::Diagnostic::new(
				&CONC010,
				location,
				format!(
					"asynchronous mode is off, so {name} runs as one blocking call, which can't wait on target `{}`: {chain}; build with `--asynchronous=true`",
					self.target()
				),
			);
			self.push_diagnostic(entry, diagnostic);
		}
	}
}

impl Walker<'_> {
	// ── interleaving points (A1, A2) ──────────────────────────────────────

	/// At an `await` or a loop back-edge of async code, other tasks may run
	/// and change the module-level `mutable` values: what is known about
	/// them is forgotten, and the references into them are invalidated
	/// (they must be declared again).
	pub(crate) fn forget_module_facts(&mut self, n: NodeId) {
		self.forget_facts(n, false);
	}

	/// [`Walker::forget_module_facts`], at the back-edge of a loop of the top
	/// level or of a test when `top_level`: the module-level values that
	/// only the top level's own code changes keep their facts (no other
	/// task can change them while this one yields).
	fn forget_facts(&mut self, n: NodeId, top_level: bool) {
		if !self.body.flow.reachable {
			return;
		}
		let places: Vec<PlaceId> = self
			.body
			.flow
			.facts
			.iter()
			.map(|(place, _)| place)
			.filter(|&place| {
				self.is_shared_place(place) && !(top_level && self.top_level_only(place))
			})
			.collect();
		for place in places {
			self.drop_place_facts(place);
		}
		let refs = self.body.flow.refs.clone();
		for (symbol, state) in refs {
			let current = self.facts.refs.get(state).clone();
			if current.invalidated.is_some()
				|| !current.places.iter().any(|&place| {
					self.is_shared_place(place) && !(top_level && self.top_level_only(place))
				}) {
				continue;
			}
			let next = self.facts.refs.state(crate::flow::refs::RefState {
				invalidated: Some((n, false)),
				reported: false,
				..current
			});
			self.body.flow.set_ref_state(symbol, next);
		}
	}

	/// Whether a place is (below) a module-level `mutable` value: other
	/// tasks may change it while this one waits.
	pub(crate) fn is_shared_place(&self, place: PlaceId) -> bool {
		let Some(symbol) = self.place_symbol(place) else {
			return false;
		};
		let data = self.a.symbols.symbol(symbol);
		matches!(data.kind, SymbolKind::Mutable | SymbolKind::Reactive)
			&& matches!(
				self.a.symbols.scope(data.scope).kind,
				ScopeKind::Module | ScopeKind::Namespace
			)
	}

	/// Whether a place is below a module-level value of this file that only
	/// the code of the top level changes: declared in the module's scope,
	/// not exported, not another file's (its proxy, `module_key`, or an
	/// alias), and named in no function, lambda, `start do` block or
	/// test of the file (`other_code_names`), so no other task can change it.
	fn top_level_only(&self, place: PlaceId) -> bool {
		let Some(symbol) = self.place_symbol(place) else {
			return false;
		};
		let data = self.a.symbols.symbol(symbol);
		if self.a.symbols.scope(data.scope).kind != ScopeKind::Module
			|| matches!(self.view(data.decl_node), View::ExportValue { .. })
			|| self.modules.proxies.contains_key(&symbol)
			|| self.modules.aliases.contains_key(&symbol)
		{
			return false;
		}
		let name = self.s.types.syms.resolve(data.name);
		self.tasks
			.other_code_names
			.as_ref()
			.is_some_and(|names| !names.contains(name))
	}

	/// The names used in the bodies of the functions, lambdas, `start do`
	/// blocks and tests of the file (by text: a local of the same name
	/// counts too, which only makes the analysis forget more). Empty when
	/// the file has no `start`, `submit` or `watch` block: then no other
	/// task runs its code (the other modules can't see its top level).
	fn other_code_names(&self) -> std::collections::HashSet<String> {
		let mut names = std::collections::HashSet::new();
		let mut starts = false;
		let mut stack = vec![(NodeId::new(self.tree.root), false)];
		while let Some((node, inside)) = stack.pop() {
			let view = self.view(node);
			let inside = inside
				|| match view {
					View::Lambda { .. } | View::Test { .. } | View::Watch(_) => true,
					View::Start(operand) => matches!(self.view(operand), View::Do(_)),
					_ => false,
				};
			match view {
				View::Start(_) | View::Watch(_) => starts = true,
				View::Access { members, .. }
					if members
						.last()
						.is_some_and(|member| self.tree.text(member.index()) == "submit") =>
				{
					starts = true;
				}
				View::Name(_) if inside => {
					names.insert(self.tree.text(node.index()).to_string());
				}
				_ => {}
			}
			for child in crate::syntax::children(&self.tree, node) {
				stack.push((child, inside));
			}
		}
		if !starts {
			names.clear();
		}
		names
	}

	/// The back-edge of a loop (a new round of its body): in async code, an
	/// interleaving point (the lead's amendment of A2: the backend yields
	/// there when the turn has lasted too long). In the body of an async
	/// function, an async lambda or a `start do`, the module-level values
	/// are forgotten; at the top level of a program and in a test (async
	/// contexts too, `design/decisions.md`), only those that the code of
	/// other tasks may change: the top level's own variables keep their
	/// narrowing.
	pub(crate) fn loop_back_edge(&mut self) {
		if self.in_parallel_body() {
			return;
		}
		let in_async_function = (self.body.functions.last())
			.is_some_and(|cx| cx.reactive.is_none() && cx.is_async && !cx.test);
		let top_level = self.top_level();
		if !in_async_function && !top_level {
			return;
		}
		let Some(node) = self.body.loops.last().map(|cx| cx.node) else {
			return;
		};
		self.forget_facts(node, top_level);
		// other tasks' flush points may run the `watch` blocks
		self.mark_flushed_references(node);
		if !top_level {
			self.forget_reactive_facts(REACTIVE);
		}
	}

	/// Whether the code walked is the top level of a program or a test,
	/// whose own module-level values only it changes (`top_level_only`).
	fn top_level(&mut self) -> bool {
		let top_level = match self.body.functions.last() {
			Some(cx) => cx.reactive.is_none() && cx.test,
			None => self.s.role(self.file) == FileRole::Program,
		};
		if top_level && self.tasks.other_code_names.is_none() {
			self.tasks.other_code_names = Some(self.other_code_names());
		}
		top_level
	}

	// ── tasks and references (A2) ─────────────────────────────────────────

	/// A started call: a kept task borrows the places of its arguments
	/// (read), those its effects change (written), its requirements and a
	/// worker's handle; a detached one copies its arguments (moved at their
	/// last use, A12) and can't use requirements (`CONC017`).
	fn start_task_borrows(
		&mut self,
		n: NodeId,
		call: NodeId,
		detached: bool,
		writes: Vec<PlaceId>,
	) {
		let arguments = self.call_arguments(call);
		let provided = self.a.requirement_args.get(&call).is_some_and(|args| {
			args.iter()
				.any(|arg| matches!(arg, crate::analysis::RequirementArg::Provided(_)))
		});
		let required = self
			.a
			.requirement_args
			.get(&call)
			.is_some_and(|args| !args.is_empty());
		// the local functions it runs: the task runs them as a `start do`
		// runs its block
		let closures = match (self.view(call), self.a.calls.get(&call)) {
			(View::Call { callee, .. }, Some(info)) => self.called_closures(callee, info),
			_ => Vec::new(),
		};
		let captures: Vec<SymbolId> = closures
			.iter()
			.filter_map(|closure| self.a.functions.get(closure))
			.flat_map(|info| info.captures.iter().copied())
			.collect();
		if detached {
			// they outlive the statement: they copy what they capture (A12),
			// which must be copyable (`CONC017`, not the `MEM004` of a stored closure)
			for &closure in &closures {
				let lambda = self.a.functions.get(&closure).map(|info| info.lambda);
				self.snapshot_closure(lambda.unwrap_or(closure), n);
			}
			self.check_detached_captures(n, &captures, &|_| true);
			if required {
				self.report_detached_use(n, "a requirement".to_string(), GIVE_OWNED_VALUES);
			}
			// it owns values, never the starter's places (decisions.md)
			if let Some(reference) = self.reference_argument(call) {
				let what = format!("`{}` as a reference", self.tree.text(reference.index()));
				let fix = "keep the task and await it, or declare the parameter without `in`";
				self.report_detached_use(n, what, fix);
			}
			let mut values: Vec<NodeId> = arguments
				.into_iter()
				.map(|value| self.strip_groups(value))
				.collect();
			values.sort_by_key(|value| self.tree.spans[value.index()].start);
			for &value in &values {
				// the functions given outlive the statement: they escape, and
				// keep the callbacks of the function they come from (callbacks.rs)
				self.escape(value, n);
			}
			// copied, or moved by the store's rule (moves.rs, foreign.rs)
			let rule = "the arguments of a detached `start` are taken";
			self.note_ordered_stores(&values, ("argument", rule));
			if let Some(info) = self.a.starts.get_mut(&n) {
				info.copies = values.into_iter().map(|value| (value, false)).collect();
			}
			return;
		}
		// what they capture is read until the task ends
		let reads = self.task_reads(&captures);
		// a worker's call copies its arguments to the worker's thread, not
		// its handle (the receiver)
		let worker = match self.view(call) {
			View::Call { callee, .. } => Some(callee).filter(|&callee| {
				let receiver = self.callee_receiver_type(callee);
				receiver.is_some_and(|ty| {
					matches!(self.s.types.kind(ty), TypeKind::Sync(SyncKind::Worker, _))
				})
			}),
			_ => None,
		};
		// (an `await` whose value may be a task leaves it running: no excuse)
		let awaited = (self.tasks.awaited_start == Some(n)
			&& !self.s.types.may_carry_task(self.type_of(call)))
			|| worker.is_some();
		let mut borrow = Borrow {
			reads,
			writes,
			provided,
			..Borrow::default()
		};
		let lent = self.tasks.lent.len();
		self.borrow_arguments(n, &arguments, (awaited, false, None), &mut borrow);
		if let Some(callee) = worker {
			self.tasks.lent.truncate(lent);
			let handle = self.callee_receiver_places(callee);
			let sent = (borrow.reads.iter())
				.filter(|&&place| !handle.iter().any(|&used| self.may_overlap(used, place)));
			borrow.copied = sent.copied().collect();
		}
		self.read_later(borrow.reads.iter().copied());
		self.add_task(n, borrow);
	}

	/// The first argument of `call` given to a reference parameter (`in owner`).
	fn reference_argument(&self, call: NodeId) -> Option<NodeId> {
		let View::Call { callee, .. } = self.view(call) else {
			return None;
		};
		let TypeKind::Function(sig) = self.s.types.kind(self.type_of(callee)) else {
			return None;
		};
		let params = self.s.types.params(self.s.types.sig(sig).params);
		let arguments = &self.a.calls.get(&call)?.arguments;
		let skip = arguments.len().saturating_sub(params.len());
		(params.iter().zip(&arguments[skip..]))
			.filter(|(param, _)| param.reference.is_some())
			.find_map(|(_, argument)| self.argument_values(argument).first().copied())
	}

	/// The values the arguments of `call` give.
	fn call_arguments(&self, call: NodeId) -> Vec<NodeId> {
		let arguments = self.a.calls.get(&call).map(|info| info.arguments.iter());
		(arguments.into_iter().flatten())
			.flat_map(|argument| self.argument_values(argument))
			.collect()
	}

	/// The lender rule: code that may wait keeps its facts about its
	/// parameters, so a `watch` block must not change a place lent to it
	/// (`REF013`, once the blocks' effects are known), nor another task: a
	/// module-level value that can change, unless the top level lends its own.
	fn lend(&mut self, n: NodeId, place: PlaceId) {
		let always =
			self.is_shared_place(place) && !(self.top_level() && self.top_level_only(place));
		if self.quiet == 0 && (always || self.place_kinds(place) & FLUSHED != 0) {
			self.tasks.lent.push((n, place, always));
		}
	}

	/// The values an argument gives (a receiver: its target).
	fn argument_values(&self, argument: &Argument) -> Vec<NodeId> {
		match argument {
			Argument::Given(value) => vec![*value],
			Argument::Variadic(values) => values.clone(),
			Argument::Receiver(callee) => match self.view(self.strip_groups(*callee)) {
				View::Access { target, .. } => vec![target],
				_ => Vec::new(),
			},
			_ => Vec::new(),
		}
	}

	/// What a kept task (`task`: its `start`, or a call whose result is
	/// one) uses through the arguments given to it: the places of those
	/// that are places (`copied` when loaded: bound by value), `modifies`
	/// them too; through a call into a cycle, those it may use (`condition`).
	/// A temporary given dies at the end of the statement (`CONC018`),
	/// unless the task is `awaited` there. A spread counts as its source.
	fn borrow_arguments(
		&mut self,
		task: NodeId,
		values: &[NodeId],
		(awaited, modifies, condition): (bool, bool, Option<CycleParameter>),
		borrow: &mut Borrow,
	) {
		for &value in values {
			// a spread is judged by what it spreads (`...values` borrows `values`)
			let value = match self.view(self.strip_groups(value)) {
				View::Spread(source) => self.strip_groups(source),
				_ => self.strip_groups(value),
			};
			if !awaited {
				self.check_temporary_argument(task, value, condition);
			}
			if !matches!(
				self.view(value),
				View::Name(_)
					| View::Access { .. }
					| View::OptionalAccess { .. }
					| View::Index { .. }
			) {
				continue;
			}
			let places = self.places_of(value);
			let loaded = self.is_loaded(self.type_of(value));
			// a shared handle is a copy of the same object
			let handle = matches!(self.s.types.kind(self.type_of(value)),
				TypeKind::Sync(kind, _) if kind.is_handle());
			for &place in places.iter().filter(|_| !loaded && !handle) {
				self.lend(task, place);
			}
			if let Some(parameter) = condition {
				let arguments = places
					.iter()
					.map(|&place| CycleArgument { place, parameter });
				borrow.cycle.extend(arguments.filter(|_| !loaded));
				continue;
			}
			if loaded {
				borrow.copied.extend(places.iter().copied());
			}
			if modifies {
				borrow.writes.extend(places.iter().copied());
			}
			borrow.reads.extend(places);
		}
	}

	/// A call whose result is a task that borrows some of its arguments
	/// (decision E3l): the result holds them as a `start` of the call would,
	/// until it ends (`REF013`), and can't leave their scope (`CONC018`).
	/// The parameters borrowed are a fact of the callee (`result_borrows`,
	/// `Parameter::borrowed`). The arguments of a callee whose fact may still
	/// grow (a cycle, settled by `finish_result_borrows`) are kept with
	/// their parameter: what they make wrong holds if it turns out used.
	/// An omitted default is a temporary of the call.
	fn borrow_call_result(&mut self, n: NodeId, target: &Target, awaited: bool) {
		let result = self.type_of(n);
		if !self.s.types.may_carry_task(result) {
			return;
		}
		// awaiting the call gives its task (`async`) or the task's value: one
		// that may be a task leaves it running, excusing no temporary
		let called = match self.view(n) {
			View::Call { callee, .. } => Some(self.strip_groups(callee)),
			_ => None,
		};
		let signature =
			called.and_then(|callee| self.signature_of(self.optional_callable_type(callee)));
		let is_async = signature
			.as_ref()
			.is_some_and(|signature| signature.is_async);
		// (a value that isn't a task can't be awaited: it keeps its tasks)
		let task = self.strip_none(result).0;
		let awaited = awaited
			&& !is_async
			&& matches!(self.s.types.kind(task),
				TypeKind::Task(value, _) if !self.s.types.may_carry_task(value));
		let Some(CallInfo {
			callee,
			mut arguments,
		}) = self.a.calls.get(&n).cloned()
		else {
			return;
		};
		// each parameter: its cycle, what the task does with it, its type
		type Used = (Option<CycleParameter>, ResultBorrow, TypeId);
		let parameters: Vec<Used> = match (callee, target) {
			(Callee::Function(declaration), _) => {
				// a function being walked, or one that called one: a cycle
				let walking = self.walking_functions.iter();
				let reached = (walking
					.clone()
					.position(|&function| function == declaration))
				.or_else(|| self.tasks.cycle_low.get(&declaration).copied());
				if let (Some(low), Some(&caller)) = (reached, walking.last()) {
					let known = self.tasks.cycle_low.entry(caller).or_insert(low);
					*known = (*known).min(low);
				}
				let Some(info) = self.a.functions.get(&declaration) else {
					return;
				};
				(info.params.iter())
					.map(|param| {
						let ty = self.a.symbols.symbol(param.symbol).ty;
						match reached {
							Some(low) => (Some((param.symbol, low)), ResultBorrow::Modifies, ty),
							None => {
								let fact = self.result_borrows.get(&param.symbol).copied();
								(None, fact.unwrap_or_default(), ty)
							}
						}
					})
					.collect()
			}
			_ => match self.interface_parameters(target) {
				Some(parameters) => (parameters.iter())
					.map(|param| (None, param.borrowed, param.ty))
					.collect(),
				// no fact: a function value, whose tasks may use every argument
				// but a function (its tasks use its own parameters only) and a
				// value moved in; a generic one returning its own type
				// parameter returns what it is given
				None if callee == Callee::Value => {
					if signature.is_some_and(|signature| {
						(self.s.types.list_items(signature.generics)).contains(&signature.ret)
					}) {
						return;
					}
					arguments = (arguments.iter())
						.flat_map(|argument| self.argument_values(argument))
						.filter(|&value| {
							let ty = self.type_of(value);
							!matches!(self.s.types.kind(ty), TypeKind::Function(_))
								&& !self.s.types.consumes_parameter(ty)
						})
						.map(Argument::Given)
						.collect();
					vec![(None, ResultBorrow::Reads, TypeId::NEVER); arguments.len()]
				}
				// a built-in given a function making tasks (`rows.map((row) =>
				// start upload(row))`): they may use the receiver's items,
				// unless the callbacks get copies (the other arguments, an
				// accumulator, are moved in)
				None if self.gives_task_function(&arguments) => {
					arguments = match called.map(|callee| self.view(callee)) {
						Some(View::Access { target, .. } | View::OptionalAccess { target, .. })
							if self.lends_items(self.type_of(target)) =>
						{
							vec![Argument::Given(target)]
						}
						_ => Vec::new(),
					};
					vec![(None, ResultBorrow::Reads, TypeId::NEVER)]
				}
				None => return,
			},
		};
		// its task changes the module values the effects of the call and its
		// arguments change (over-approximated: the callee's own writes count)
		let mut borrow = Borrow::default();
		borrow
			.writes
			.extend(self.module_writes(n, &self.tasks.written));
		for ((condition, used, ty), argument) in parameters.into_iter().zip(&arguments) {
			if used == ResultBorrow::None {
				continue;
			}
			// the callee owns an omitted default: destroyed when it returns,
			// even when its task is awaited in the statement
			if matches!(argument, Argument::Default)
				&& !self
					.s
					.types
					.flags(ty)
					.contains(TypeFlags::TRIVIALLY_COPYABLE)
			{
				let message = "this task uses the default value of a parameter, which the function destroys when it returns, while the task still runs: declare the value first (`let value = …`) and give it to the call";
				self.refuse_escape(n, n, message.to_string(), condition);
			}
			let values = self.argument_values(argument);
			let modifies = used == ResultBorrow::Modifies;
			self.borrow_arguments(n, &values, (awaited, modifies, condition), &mut borrow);
		}
		if borrow.reads.is_empty() && borrow.writes.is_empty() && borrow.cycle.is_empty() {
			return;
		}
		self.label_task(n);
		let cycle = borrow.cycle.iter().map(|argument| argument.place);
		self.read_later(borrow.reads.iter().copied().chain(cycle));
		self.tasks.groups.insert(n, vec![n]);
		self.add_task(n, borrow);
	}

	/// The module values the effects of call `n` and of its arguments change.
	fn module_writes(&self, n: NodeId, written: &[(NodeId, PlaceId)]) -> Vec<PlaceId> {
		(written.iter())
			.filter(|&&(node, place)| {
				self.within(node, n)
					&& (self.place_symbol(place)).is_some_and(|root| self.is_module_level(root))
			})
			.map(|&(_, place)| place)
			.collect()
	}

	/// Whether `node` is in the source of `outer`.
	fn within(&self, node: NodeId, outer: NodeId) -> bool {
		let span = |node: NodeId| &self.tree.spans[node.index()];
		span(outer).start <= span(node).start && span(node).end <= span(outer).end
	}

	/// Whether a value of type `ty` gives its callbacks items they may
	/// borrow: not copies (`is_loaded`).
	fn lends_items(&self, ty: TypeId) -> bool {
		match self.s.types.kind(ty) {
			TypeKind::Collection(kind, item, key) => {
				!self.is_loaded(item) || (kind == CollKind::Map && !self.is_loaded(key))
			}
			TypeKind::Iterator(item, _) => !self.is_loaded(item),
			TypeKind::Union(list) => (self.s.types.list_items(list).iter())
				.any(|&member| member != TypeId::NONE && self.lends_items(member)),
			_ => !self.is_loaded(ty),
		}
	}

	/// Whether a call is given a function whose result may carry a task.
	fn gives_task_function(&self, arguments: &[Argument]) -> bool {
		(arguments.iter())
			.flat_map(|argument| self.argument_values(argument))
			.any(|value| {
				(self.signature_of(self.type_of(value)))
					.is_some_and(|signature| self.s.types.may_carry_task(signature.ret))
			})
	}

	/// The parameters of another file's function, as its interface publishes them.
	fn interface_parameters(&self, target: &Target) -> Option<&[crate::modules::Parameter]> {
		let Target::External(_, _, _, Some((module, declaration))) = target else {
			return None;
		};
		let interface = self.s.interface(*module)?;
		interface.parameters.get(declaration).map(Vec::as_slice)
	}

	/// The values a call gives to the parameters whose task ends in it
	/// (`finish_ending_parameters`, `Parameter::ends_in_call`).
	fn ending_arguments(&self, n: NodeId, target: &Target) -> Vec<NodeId> {
		let Some(CallInfo { callee, arguments }) = self.a.calls.get(&n) else {
			return Vec::new();
		};
		let ending: Vec<bool> = match callee {
			Callee::Function(declaration) => match self.a.functions.get(declaration) {
				Some(info) => (info.params.iter())
					.map(|param| self.ending_parameters.contains(&param.symbol))
					.collect(),
				None => return Vec::new(),
			},
			_ => match self.interface_parameters(target) {
				Some(parameters) => parameters.iter().map(|param| param.ends_in_call).collect(),
				None => return Vec::new(),
			},
		};
		(ending.into_iter().zip(arguments))
			.filter(|(ends, _)| *ends)
			.flat_map(|(_, argument)| self.argument_values(argument))
			.collect()
	}

	/// The tasks `value` certainly gives (decision "Task certain ends"): a
	/// `start`; a call whose result borrows its arguments; a combinator
	/// over an array literal, the certain tasks of its items, or over a
	/// certain collection; a `let` local, or a `Task` local never assigned
	/// again, those of its declaration's value; a
	/// `do` block's value; an `await` whose value may be a task, those of
	/// its operand. Anything else (an `if` giving either of two tasks)
	/// gives none for certain.
	fn certain_tasks(&self, value: NodeId) -> Vec<NodeId> {
		let value = self.strip_groups(value);
		match self.view(value) {
			View::Start(_) => vec![value],
			View::Call { .. } => {
				let group = self.tasks.groups.get(&value);
				let arguments = self
					.a
					.calls
					.get(&value)
					.map(|call| call.arguments.as_slice());
				match (group, arguments) {
					(Some(group), _) if group == &[value] => vec![value],
					// a combinator: the certain tasks of an array literal's items,
					// or of a collection given whole (`Task.all(spawn(values))`)
					(Some(_), Some([Argument::Given(items)])) => {
						match self.view(self.strip_groups(*items)) {
							View::Array { items } => items
								.iter()
								.flat_map(|item| self.certain_tasks(item))
								.collect(),
							_ => self.certain_tasks(*items),
						}
					}
					_ => Vec::new(),
				}
			}
			View::Name(_) => {
				let Resolution::Local(symbol) = self.a.resolution(value) else {
					return Vec::new();
				};
				let data = self.a.symbols.symbol(symbol);
				match self.view(data.decl_node) {
					View::Declaration {
						value: Some(declared),
						..
					} if !self.tasks.assigned.contains_key(&symbol)
						&& match data.kind {
							// nothing leaves a `let` collection: given whole
							SymbolKind::Let => self.s.types.may_carry_task(data.ty),
							SymbolKind::Mutable => {
								matches!(self.s.types.kind(data.ty), TypeKind::Task(..))
							}
							_ => false,
						} =>
					{
						self.certain_tasks(declared)
					}
					_ => Vec::new(),
				}
			}
			View::Do(body) => match self.view(body) {
				View::Block { statements } => statements
					.last()
					.map_or_else(Vec::new, |last| self.certain_tasks(last)),
				_ => Vec::new(),
			},
			View::Await(operand) if self.s.types.may_carry_task(self.type_of(value)) => {
				self.certain_tasks(operand)
			}
			_ => Vec::new(),
		}
	}

	/// The `Task` parameters of a declared function that its body and its
	/// defaults only cancel or await (`task.cancel()`, `await task` when the
	/// task's value can't hold a task), outside the functions and `start`s it
	/// creates: the task given to one ends in the call (a task left in its
	/// scope is cancelled when the scope ends), so the call's result doesn't
	/// hold it (`ending_arguments`).
	pub(crate) fn finish_ending_parameters(&mut self, declaration: Option<NodeId>) {
		let Some(info) = declaration.and_then(|declaration| self.a.functions.get(&declaration))
		else {
			return;
		};
		let mut ending: Vec<SymbolId> = (info.params.iter())
			.map(|param| param.symbol)
			.filter(|&symbol| {
				let ty = self.a.symbols.symbol(symbol).ty;
				matches!(self.s.types.kind(ty), TypeKind::Task(..))
			})
			.collect();
		// each node, and whether a function or a `start` it is in runs later
		let defaults = info.params.iter().filter_map(|param| param.default);
		let mut stack: Vec<(NodeId, bool)> = (defaults.chain([info.body]))
			.map(|node| (node, false))
			.collect();
		let named =
			|w: &Self, value: NodeId| matches!(w.view(w.strip_groups(value)), View::Name(_));
		// what awaiting it gives may be (or hold) a task, which can be kept
		let gives_task = |w: &Self, value: NodeId| match w.s.types.kind(w.type_of(value)) {
			TypeKind::Task(result, _) => {
				w.s.types.is_move_only(result)
					|| w.s.types.flags(result).contains(TypeFlags::HAS_PARAM)
			}
			_ => true,
		};
		while let Some((node, later)) = stack.pop() {
			if ending.is_empty() {
				return;
			}
			match self.view(node) {
				View::Await(operand)
					if !later && named(self, operand) && !gives_task(self, operand) =>
				{
					continue;
				}
				View::Call { callee, .. }
					if !later && self.builtin_path(node, callee) == Some("Task#cancel") =>
				{
					if let View::Access { target, .. } = self.view(self.strip_groups(callee))
						&& named(self, target)
					{
						continue;
					}
				}
				View::Name(_) => {
					if let Resolution::Local(symbol) = self.a.resolution(node) {
						ending.retain(|&parameter| parameter != symbol);
					}
				}
				_ => {}
			}
			let later = later || matches!(self.view(node), View::Lambda { .. } | View::Start(_));
			let children = crate::syntax::children(&self.tree, node);
			stack.extend(children.map(|child| (child, later)));
		}
		self.ending_parameters.extend(ending);
	}

	/// The places a task reads when it runs: they are never moved (moves.rs).
	fn read_later(&mut self, reads: impl IntoIterator<Item = PlaceId>) {
		let roots: Vec<SymbolId> = (reads.into_iter())
			.filter_map(|place| self.place_symbol(place))
			.collect();
		self.note_read_later(&roots, None);
	}

	/// The name a task is declared with (`let task = start …`), for messages.
	fn label_task(&mut self, n: NodeId) {
		if let Some(statement) = self.statement
			&& let View::Declaration {
				name,
				value: Some(declared),
				..
			} = self.view(statement)
			&& self.strip_groups(declared) == n
		{
			self.tasks.labels.insert(n, name);
		}
	}

	/// An argument of a kept task that is a temporary owning memory
	/// (`start f(Channel(String) { capacity = 1 })`): it is destroyed at the
	/// end of the statement, while the task borrows it (`CONC018`; when the
	/// task borrows it only if a parameter of a cycle turns out borrowed,
	/// once the cycle is settled).
	fn check_temporary_argument(
		&mut self,
		start: NodeId,
		value: NodeId,
		condition: Option<CycleParameter>,
	) {
		// a field or an item is a temporary when what it is read from is one,
		// unless that is a call's reference result (`pick(holders).values`)
		let mut root = value;
		while let View::Access { target, .. }
		| View::OptionalAccess { target, .. }
		| View::Index { target, .. }
		| View::Try(target) = self.view(root)
		{
			root = self.strip_groups(target);
		}
		let refers =
			(self.reference_results.get(&root)).is_some_and(|result| !result.places.is_empty());
		if (refers && root != value)
			|| matches!(
				self.view(root),
				View::Name(_)
					| View::String(_)
					| View::Integer(_)
					| View::Float(_)
					| View::Boolean(_)
					| View::None
			) {
			return;
		}
		let ty = self.type_of(value);
		if self.s.types.is_recovering(ty)
			|| self
				.s
				.types
				.flags(ty)
				.contains(TypeFlags::TRIVIALLY_COPYABLE)
		{
			return;
		}
		let message = format!(
			"this task borrows `{}`, a temporary value destroyed at the end of the statement while the task still runs: declare it first (`let value = …`) and give the task its name",
			self.tree.text(value.index())
		);
		self.refuse_escape(start, value, message, condition);
	}

	/// `CONC018` at `at` for the task of `start`, once per task; with a
	/// `condition`, only if that parameter of a cycle turns out used.
	fn refuse_escape(
		&mut self,
		start: NodeId,
		at: NodeId,
		message: String,
		condition: Option<CycleParameter>,
	) {
		let diagnostic = self.diagnostic(&CONC018, at, message);
		let condition = condition.map(|parameter| Condition::Cycle(parameter, ResultBorrow::Reads));
		self.report_when(Some((start, CONC018.id)), diagnostic, condition);
	}

	/// Reports a diagnostic once per `key`, or as a flow diagnostic without
	/// one; with a condition, once it is settled, if it holds. A condition
	/// belongs to the flow round that made it (`end_conditionals`).
	pub(crate) fn report_when(
		&mut self,
		key: Option<(NodeId, &'static str)>,
		diagnostic: crate::diagnostics::Diagnostic,
		condition: Option<Condition>,
	) {
		match (condition, key) {
			(Some(condition), _) if self.quiet == 0 => {
				let conditional = Conditional {
					condition,
					key,
					round: self.current_round(),
					diagnostic,
				};
				self.tasks.conditional.push(conditional);
			}
			(Some(_), _) => {}
			(None, None) => self.report_flow(diagnostic),
			(None, Some(key)) if self.reported_once.insert(key) => self.report(diagnostic),
			(None, Some(_)) => {}
		}
	}

	/// A flow round starts (`push_flow_buffer`): the conditions its body
	/// makes in it are its own.
	pub(super) fn start_conditionals(&mut self) {
		self.tasks.rounds.0 += 1;
		let round = self.tasks.rounds.0;
		self.tasks.rounds.1.push(round);
	}

	/// A flow round ends (its buffer popped): a discarded one takes its
	/// conditions with it; a kept one gives them to the round around it in
	/// the same body, or keeps them for good (a function's walk is done).
	pub(super) fn end_conditionals(&mut self, keep: bool) {
		let Some(round) = self.tasks.rounds.1.pop() else {
			return;
		};
		let around = self.current_round();
		match keep {
			false => (self.tasks.conditional).retain(|waiting| waiting.round != Some(round)),
			true => (self.tasks.conditional.iter_mut())
				.filter(|waiting| waiting.round == Some(round))
				.for_each(|waiting| waiting.round = around),
		}
	}

	/// The open flow round of the current body, if any.
	fn current_round(&self) -> Option<u32> {
		match self.body.flow_buffers.is_empty() {
			true => None,
			false => self.tasks.rounds.1.last().copied(),
		}
	}

	/// The end of the walk of a declared function. In a cycle that closes
	/// lower (`cycle_low`), what waits on it waits for that function. A
	/// cycle that closes here is settled: the parameters its returned tasks
	/// use grow along the calls of the cycle until nothing changes (the
	/// least answer), then the diagnostics that depended on them are
	/// reported. A lambda belongs to its function's walk.
	pub(crate) fn finish_result_borrows(&mut self, declaration: Option<NodeId>) {
		let walking = self.walking_functions.iter();
		let Some(index) =
			declaration.and_then(|declaration| walking.clone().position(|&f| f == declaration))
		else {
			return;
		};
		let declaration = self.walking_functions[index];
		let low = self
			.tasks
			.cycle_low
			.get(&declaration)
			.copied()
			.unwrap_or(index);
		if low < index {
			let lower = |position: &mut usize| *position = (*position).min(low);
			self.tasks
				.cycle_edges
				.iter_mut()
				.for_each(|edge| lower(&mut edge.2));
			for waiting in &mut self.tasks.conditional {
				if let Condition::Cycle(parameter, _) = &mut waiting.condition {
					lower(&mut parameter.1);
				}
			}
			self.tasks.cycle_low.values_mut().for_each(lower);
			return;
		}
		let (edges, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.tasks.cycle_edges)
			.into_iter()
			.partition(|edge| edge.2 >= index);
		self.tasks.cycle_edges = waiting;
		let mut changed = true;
		while changed {
			changed = false;
			for &(callee, caller, _) in &edges {
				let Some(&used) = self.result_borrows.get(&callee) else {
					continue;
				};
				if self
					.result_borrows
					.get(&caller)
					.is_none_or(|&known| known < used)
				{
					self.result_borrows.insert(caller, used);
					changed = true;
				}
			}
		}
		// in place: the flushed reads waiting for the end of the walk stay
		let ready: Vec<_> = (self.tasks.conditional)
			.extract_if(.., |conditional| {
				matches!(conditional.condition, Condition::Cycle((_, position), _) if position >= index)
			})
			.collect();
		for conditional in ready {
			let Condition::Cycle((parameter, _), needed) = conditional.condition else {
				continue;
			};
			let used = self.result_borrows.get(&parameter).copied();
			if used.unwrap_or_default() >= needed {
				self.report_when(conditional.key, conditional.diagnostic, None);
			}
		}
		self.tasks.cycle_low.retain(|_, position| *position < index);
	}

	/// The end of the file's walk: a read after a flush point, or a place
	/// lent across a wait, is reported if an effect of a `watch` block of
	/// the file reaches it, as a call with that effect would.
	pub(crate) fn finish_flushed_references(&mut self) {
		let effects = self.watch_effects.clone();
		for (n, place, always) in std::mem::take(&mut self.tasks.lent) {
			if always || (effects.iter()).any(|effect| self.may_overlap(effect.place, place)) {
				let text = self.place_text(place);
				let message = format!(
					"`{text}` may be changed by another task or a `watch` block while the code it is lent to waits: give it a copy"
				);
				let diagnostic = self.diagnostic(&REF013, n, message);
				self.report_when(Some((n, REF013.id)), diagnostic, None);
			}
		}
		// the cycles are settled: only the flushed reads are left
		for conditional in std::mem::take(&mut self.tasks.conditional) {
			let reached = match conditional.condition {
				Condition::Flushed(symbol, state) => {
					let state = self.facts.refs.get(state).clone();
					(effects.iter()).any(|effect| {
						self.change_reaches(symbol, &state, effect.place, effect.invalidates)
							.1
					})
				}
				Condition::Iterated(collection) => (effects.iter()).any(|effect| {
					self.iteration_breaks(collection, effect.place, effect.invalidates)
				}),
				Condition::Cycle(..) => false,
			};
			if reached {
				self.report_when(conditional.key, conditional.diagnostic, None);
			}
		}
	}

	/// A `start do`: a kept task borrows the locals it uses and the places
	/// its effects change; a detached one copies the locals it uses
	/// (`CONC017` for a reference or a move-only value, which can't be
	/// copied, and for a requirement).
	///
	/// `provided`: a call of its body gets a requirement from a `provide`
	/// (counted while the body was walked, not by scanning it again).
	fn start_do_borrows(
		&mut self,
		n: NodeId,
		cx: &FnCx,
		writes: Vec<PlaceId>,
		detached: bool,
		provided: bool,
	) {
		if self.a.starts.get(&n).and_then(|info| info.block).is_none() {
			return;
		}
		if detached {
			let through = |symbol| {
				cx.called_captures
					.iter()
					.any(|&(captured, _)| captured == symbol)
			};
			self.check_detached_captures(n, &cx.captures, &through);
			if provided {
				self.report_detached_use(n, "a requirement".to_string(), GIVE_OWNED_VALUES);
			}
			// the module-level values (the top level's included) are read,
			// not copied: they are not captured (`concurrency.md`, tasks)
			let copies = cx
				.captures
				.iter()
				.filter(|&&symbol| {
					let scope = self.a.symbols.symbol(symbol).scope;
					!matches!(self.a.symbols.scope(scope).kind, ScopeKind::Module)
				})
				.map(|&symbol| (self.a.symbols.symbol(symbol).decl_node, false))
				.collect();
			if let Some(info) = self.a.starts.get_mut(&n) {
				info.copies = copies;
			}
			return;
		}
		let reads = self.task_reads(&cx.captures);
		self.add_task(
			n,
			Borrow {
				reads,
				writes,
				provided,
				..Borrow::default()
			},
		);
	}

	/// The places a kept task reads until it ends: those of the locals it
	/// captures (a `start do`'s, or the local functions' a started call runs).
	fn task_reads(&mut self, captures: &[SymbolId]) -> Vec<PlaceId> {
		captures
			.iter()
			.flat_map(|&symbol| self.symbol_places(symbol))
			.collect()
	}

	/// `CONC017` for what a detached task captures and can't copy: a
	/// reference, a requirement, a value that can only be moved. A `start do`
	/// block copies a loaded reference at the `start`, except one it reaches
	/// through a local function declared outside it (`through_functions`),
	/// which reads it where it is; a started local function copies its
	/// captures where it is declared on JavaScript, so all of its captures
	/// are reached that way (`todo.md`).
	fn check_detached_captures(
		&mut self,
		n: NodeId,
		captures: &[SymbolId],
		through_functions: &dyn Fn(SymbolId) -> bool,
	) {
		// the callbacks it uses outlive the call of the function (callbacks.rs)
		self.keep_captured_parameters(captures);
		for &symbol in captures {
			let data = self.a.symbols.symbol(symbol);
			let name = self.s.types.syms.resolve(data.name).to_string();
			let (what, fix) = match data.kind {
				_ if self.captures_reference(symbol) => (
					format!("`{name}`, a reference to a value it doesn't copy"),
					format!(
						"keep the task and await it, or copy what it needs from `{name}` with `let` before the `start`"
					),
				),
				_ if through_functions(symbol) && self.is_reference_symbol(symbol) => (
					format!(
						"`{name}`, a reference, through a function that doesn't copy it when it starts"
					),
					format!(
						"keep the task and await it, or copy what it needs from `{name}` with `let` before the `start`"
					),
				),
				SymbolKind::Requirement { .. } => (
					format!("the requirement `{name}`"),
					GIVE_OWNED_VALUES.to_string(),
				),
				_ if self.s.types.flags(data.ty).contains(TypeFlags::MOVE_ONLY) => (
					format!("`{name}`, which can't be copied (it can only be moved)"),
					GIVE_OWNED_VALUES.to_string(),
				),
				_ => continue,
			};
			self.report_detached_use(n, what, &fix);
		}
	}

	/// `CONC017`: a detached task uses what it can't copy.
	fn report_detached_use(&mut self, n: NodeId, what: String, fix: &str) {
		if !self.reported_once.insert((n, CONC017.id)) {
			return;
		}
		let message =
			format!("this task is detached, so it copies what it uses, and it uses {what}: {fix}");
		let diagnostic = self.diagnostic(&CONC017, n, message);
		self.report(diagnostic);
	}

	/// The task `symbol` may be cancelled from here on (A11). A task the
	/// function doesn't own (of the code around a closure, or module-level):
	/// it is cancelled wherever the function may run (`apply_closure_cancels`).
	pub(crate) fn note_cancelled(&mut self, symbol: SymbolId) {
		if self.body.unevaluated {
			return;
		}
		if !self.body.flow.cancelled.contains(&symbol) {
			self.body.flow.cancelled.push(symbol);
		}
		if self.is_outer_value(symbol)
			&& let Some(cx) = self.body.functions.last_mut()
			&& !cx.cancels.contains(&symbol)
		{
			cx.cancels.push(symbol);
		}
	}

	/// The closure `closure` (by lambda or declaration node) may run here:
	/// the tasks it may cancel may be cancelled from here on.
	pub(crate) fn apply_closure_cancels(&mut self, closure: NodeId) {
		if let Some(cancels) = self.closure_cancels.get(&closure).cloned() {
			for symbol in cancels {
				self.note_cancelled(symbol);
			}
		}
	}

	/// A kept task starts: it is pending until awaited, cancelled or dropped.
	/// Walked again (a loop's round), it keeps its holder.
	fn add_task(&mut self, n: NodeId, mut borrow: Borrow) {
		if let Some(walked) = self.tasks.borrows.get(&n) {
			borrow.holder = walked.holder;
		}
		self.tasks.borrows.insert(n, borrow);
		if self.body.flow.reachable && !self.body.flow.tasks.contains(&n) {
			self.body.flow.tasks.push(n);
		}
	}

	/// The `start` nodes of the tasks an expression designates: `start`s in
	/// it, the tasks of the locals it names whose type may carry one (their
	/// value and what was stored into them), of the combinators it calls,
	/// a block's value, a loop's `break` values. One walk: a local is
	/// followed once.
	fn task_starts(&self, n: NodeId) -> Vec<NodeId> {
		self.tasks_from(vec![n], Vec::new())
	}

	fn tasks_from(&self, mut stack: Vec<NodeId>, mut symbols: Vec<SymbolId>) -> Vec<NodeId> {
		let mut found = Vec::new();
		let mut seen = rustc_hash::FxHashSet::default();
		loop {
			while let Some(symbol) = symbols.pop() {
				let data = self.a.symbols.symbol(symbol);
				if !seen.insert(symbol) || !self.s.types.may_carry_task(data.ty) {
					continue;
				}
				found.extend(self.tasks.assigned.get(&symbol).into_iter().flatten());
				match self.view(data.decl_node) {
					View::Declaration {
						value: Some(value), ..
					} => stack.push(value),
					// bound by a pattern (`while let task = inner.pop()`)
					_ => found.extend(self.placed_pending_tasks()),
				}
			}
			let Some(node) = stack.pop() else {
				break;
			};
			match self.view(node) {
				View::Start(_) => {
					found.push(node);
					continue;
				}
				// a `let` or `mutable` local (of the file) is followed, a `for`
				// variable designates its iterable's tasks; a pattern, `catch` or
				// `use` binding that may carry a task, every placed pending task
				View::Name(_) => {
					if let Resolution::Local(symbol) = self.a.resolution(node) {
						let data = self.a.symbols.symbol(symbol);
						let carries = self.s.types.may_carry_task(self.type_of(node));
						match data.kind {
							SymbolKind::Let | SymbolKind::Mutable => symbols.push(symbol),
							SymbolKind::LoopVariable { .. }
								if carries
									&& let Some(iterable) = self.loop_iterable(data.decl_node) =>
							{
								stack.push(iterable);
							}
							SymbolKind::LoopVariable { .. }
							| SymbolKind::PatternBinding
							| SymbolKind::CatchBinding
							| SymbolKind::Use
							| SymbolKind::MutableUse
								if carries =>
							{
								found.extend(self.placed_pending_tasks());
							}
							_ => {}
						}
					}
					continue;
				}
				// a block designates its value
				View::Block { statements } => {
					stack.extend(statements.last());
					continue;
				}
				_ => {}
			}
			if let Some(group) = self.tasks.groups.get(&node) {
				found.extend(group.iter().copied());
			}
			// a loop designates its `break` values
			if let Some(breaks) = self.a.loop_results.get(&node) {
				stack.extend(breaks.iter().copied());
				continue;
			}
			// a call's arguments whose task ends in it are not its result
			let children = crate::syntax::children(&self.tree, node);
			stack.extend(children.filter(|child| !self.tasks.ending.contains(child)));
		}
		found.sort_unstable();
		found.dedup();
		found
	}

	/// The iterable of the `for` whose pattern declares `node`.
	fn loop_iterable(&self, mut node: NodeId) -> Option<NodeId> {
		while let Some(parent) = self.parent(node) {
			if let View::For {
				pattern, iterable, ..
			} = self.view(parent)
			{
				return (pattern == Some(node)).then_some(iterable);
			}
			node = parent;
		}
		None
	}

	/// The pending tasks a binding may hold: not an unplaced temporary, which
	/// a store into a local would place and end by scope.
	fn placed_pending_tasks(&self) -> impl Iterator<Item = NodeId> + '_ {
		(self.body.flow.tasks.iter().copied()).filter(|start| {
			self.tasks.borrows.get(start).map(|borrow| borrow.holder) != Some(Holder::Unplaced)
		})
	}

	/// Tasks that end (awaited, cancelled): their borrows too.
	fn end_tasks(&mut self, starts: &[NodeId]) {
		self.body.flow.tasks.retain(|task| !starts.contains(task));
	}

	/// The end of a block (decision of the second analyzer review): the
	/// tasks whose holder is in it are cancelled and waited for, so their
	/// borrows end (structured tasks). A task that is the block's value
	/// leaves it first.
	pub(super) fn end_block_tasks(&mut self, scope: ScopeId, value: Option<NodeId>) {
		// what it borrows must outlive the block (E3l); a function's body is
		// left by its function's exit (`task_returned`)
		let body = self.body.functions.last().map(|cx| cx.scope);
		if let Some(value) = value.filter(|_| Some(scope) != body) {
			let around = self.a.symbols.scope(scope).parent;
			self.hold_tasks(value, self.arrival(value, around), false);
			self.task_leaves(self.strip_groups(value), scope, Exit::Block);
		}
		let ended: Vec<NodeId> = (self.body.flow.tasks.iter().copied())
			.filter(
				|start| match self.tasks.borrows.get(start).map(|borrow| borrow.holder) {
					Some(Holder::Scope(holder)) => self.scope_chain(holder).any(|id| id == scope),
					_ => false,
				},
			)
			.collect();
		self.end_tasks(&ended);
	}

	/// A scope and the scopes around it, innermost first.
	fn scope_chain(&self, scope: ScopeId) -> impl Iterator<Item = ScopeId> + '_ {
		std::iter::successors(Some(scope), |&id| self.a.symbols.scope(id).parent)
	}

	/// The holder of the tasks `value` designates goes to the scope `holder`
	/// (`None`: outside the function) if it lives longer: the innermost scope
	/// holding both. Only a store into a local, whose tasks are followed
	/// wherever they go, places an unplaced task (a temporary given to a
	/// call never ends by scope).
	fn hold_tasks(&mut self, value: NodeId, holder: Option<ScopeId>, place: bool) {
		if !(self.s.types).may_carry_task(self.type_of(self.strip_groups(value))) {
			return;
		}
		for start in self.task_starts(value) {
			let Some(current) = self.tasks.borrows.get(&start).map(|borrow| borrow.holder) else {
				continue;
			};
			let raised = match (current, holder) {
				(Holder::Outside, _) | (_, None) => Holder::Outside,
				(Holder::Unplaced, Some(_)) if !place => continue,
				(Holder::Unplaced, Some(scope)) => Holder::Scope(scope),
				(Holder::Scope(current), Some(scope)) => {
					let around: Vec<ScopeId> = self.scope_chain(current).collect();
					Holder::Scope(
						self.scope_chain(scope)
							.find(|id| around.contains(id))
							.unwrap_or(current),
					)
				}
			};
			if let Some(borrow) = self.tasks.borrows.get_mut(&start) {
				borrow.holder = raised;
			}
		}
	}

	/// A call of a declared function or a function value may keep what it is
	/// given (`kept.push(tasks)` in its body): the tasks a local placed them
	/// in, given to it but not ending in it, are held outside the function,
	/// and stored into the places that may carry a task its effects write
	/// (`written`, by node: `keep(start upload(local))` into a module value).
	/// A function value without an interface (`kept`) may keep them anywhere.
	/// The result's tasks are followed by `borrow_call_result`.
	fn hold_given_tasks(&mut self, n: NodeId, written: &[(NodeId, PlaceId)], kept: bool) {
		let Some(&CallInfo {
			callee: callee @ (Callee::Function(_) | Callee::Value),
			ref arguments,
		}) = self.a.calls.get(&n)
		else {
			return;
		};
		if self.body.flow.tasks.is_empty() {
			return;
		}
		let values: Vec<NodeId> = (arguments.iter())
			.flat_map(|argument| self.argument_values(argument))
			.filter(|value| !self.tasks.ending.contains(value))
			.filter(|&value| self.s.types.may_carry_task(self.type_of(value)))
			.collect();
		let places: Vec<PlaceId> = (written.iter())
			.filter(|&&(node, place)| {
				node == n
					&& (self.place_type(place)).is_none_or(|ty| self.s.types.may_carry_task(ty))
			})
			.map(|&(_, place)| place)
			.collect();
		let function = self.body.functions.last().map(|cx| cx.scope);
		for &value in &values {
			if !places.is_empty() {
				self.task_stored(value, &places);
			}
			// a function value may keep them where its effects don't say
			if let (Callee::Value, Some(scope), true) = (callee, function, kept) {
				self.task_leaves(value, scope, Exit::Kept);
			}
		}
		self.hold_outside(self.tasks_from(values, Vec::new()));
	}

	/// A call whose effects store a task into a module value (`kept.push(start
	/// increment())` in the callee) leaves a task pending to the end, held
	/// outside: it changes the module values the call changes.
	fn keep_module_task(&mut self, n: NodeId, callee: NodeId, written: &[(NodeId, PlaceId)]) {
		let Some(CallInfo {
			callee: Callee::Function(_) | Callee::Value,
			..
		}) = self.a.calls.get(&n)
		else {
			return;
		};
		let writes = self.module_writes(n, written);
		// (a place's type isn't always known: `pair[1]` of an optional tuple)
		let root = |place| Some(self.a.symbols.symbol(self.place_symbol(place)?).ty);
		if (writes.iter())
			.filter_map(|&place| self.place_type(place).or_else(|| root(place)))
			.any(|ty| self.s.types.may_carry_task(ty))
		{
			let mut borrow = Borrow::default();
			(borrow.writes, borrow.holder) = (writes, Holder::Outside);
			self.add_task(self.strip_groups(callee), borrow);
		}
	}

	/// A function created over locals may move their tasks out when it is
	/// called: the placed tasks of the captured locals are held outside (a
	/// store into one made later is too: `hold_stored`).
	pub(crate) fn hold_captured_tasks(&mut self, closure: NodeId) {
		let Some(info) = self.a.functions.get(&closure) else {
			return;
		};
		if !self.body.flow.tasks.is_empty() {
			self.hold_outside(self.tasks_from(Vec::new(), info.captures.clone()));
		}
	}

	/// The placed tasks among `starts` are held outside the function.
	fn hold_outside(&mut self, starts: Vec<NodeId>) {
		for start in starts {
			if let Some(borrow) = self.tasks.borrows.get_mut(&start)
				&& matches!(borrow.holder, Holder::Scope(_))
			{
				borrow.holder = Holder::Outside;
			}
		}
	}

	/// Where the value of `node` (a block's last statement, a loop) goes:
	/// held by `scope`, the scope around, when the code there stores it (a
	/// declaration, an assignment), maybe through a group, a `do`, a branch
	/// or a block's value; outside otherwise (a call's argument, an operand:
	/// not followed).
	fn arrival(&self, mut node: NodeId, scope: Option<ScopeId>) -> Option<ScopeId> {
		while let Some(parent) = self.parent(node) {
			match self.view(parent) {
				View::Declaration { .. } => return scope,
				View::Assignment { value, .. } if value == Some(node) => return scope,
				View::Group(_) | View::Do(_) | View::Loop(_) => {}
				View::If { condition, .. } if condition != node => {}
				View::When { subject, .. } if subject != node => {}
				View::Block { statements } if statements.last() == Some(node) => {}
				_ => return None,
			}
			node = parent;
		}
		None
	}

	/// A local declared with a value: a store into its root.
	pub(crate) fn task_declared(&mut self, symbol: SymbolId, value: NodeId) {
		self.hold_stored(value, symbol);
	}

	/// The tasks of `value` stored into a place of `root`: held by its scope
	/// if it is a `let` or `mutable` local that may carry a task (whose
	/// tasks `tasks_from` follows) and owns what it holds, outside the
	/// function otherwise (a parameter, a capture, a module value, a value
	/// holding a reference or a synchronization handle: a guard stores into
	/// its mutex, a channel's copies share it).
	fn hold_stored(&mut self, value: NodeId, root: SymbolId) {
		let declared = self.a.symbols.symbol(root);
		let followed = matches!(declared.kind, SymbolKind::Let | SymbolKind::Mutable)
			&& self.s.types.may_carry_task(declared.ty)
			&& !self.s.types.may_share_storage(declared.ty)
			&& self.is_function_local(root)
			// a function capturing it may move its tasks out when called
			&& !(self.a.functions.values()).any(|info| info.captures.contains(&root));
		self.hold_tasks(value, followed.then_some(declared.scope), true);
	}

	/// The name of the task started at `start`, for messages.
	fn task_label(&self, start: NodeId) -> String {
		match self.tasks.labels.get(&start) {
			Some(&name) => format!("`{}`", self.tree.name(name)),
			None => format!("the task started on line {}", self.line_of(start)),
		}
	}

	/// A write of `place` (an assignment, a call's effect): the started
	/// call being checked collects it; a pending task that uses the place
	/// forbids it (`REF013`).
	pub(crate) fn task_write(&mut self, place: PlaceId, n: NodeId) {
		if let Some(collected) = &mut self.tasks.collected {
			collected.push(place);
		}
		self.tasks.written.push((n, place));
		if self.body.flow.tasks.is_empty() {
			return;
		}
		let pending = self.body.flow.tasks.clone();
		for start in pending {
			let Some(borrow) = self.tasks.borrows.get(&start) else {
				continue;
			};
			let overlaps = |used: &PlaceId| self.may_overlap(*used, place);
			let read = borrow.reads.iter().chain(&borrow.writes).any(overlaps);
			let modified = borrow.writes.iter().any(overlaps);
			let cycle: Vec<CycleParameter> = (borrow.cycle.iter())
				.filter(|argument| overlaps(&argument.place))
				.map(|argument| argument.parameter)
				.collect();
			if !read && cycle.is_empty() {
				continue;
			}
			let text = self.place_text(place);
			let task = self.task_label(start);
			// a call into a cycle reads it if its parameter turns out used
			for parameter in cycle {
				let message = format!(
					"`{text}` is read by {task}, which may still run: await it (or cancel it) first"
				);
				let diagnostic = self.diagnostic(&REF013, n, message);
				let condition = Some(Condition::Cycle(parameter, ResultBorrow::Reads));
				self.report_when(None, diagnostic, condition);
			}
			if !read {
				continue;
			}
			let verb = if modified { "modified" } else { "read" };
			let message = format!(
				"`{text}` is {verb} by {task}, which may still run: await it (or cancel it) first"
			);
			let diagnostic = self.diagnostic(&REF013, n, message);
			self.report_flow(diagnostic);
			return;
		}
	}

	/// The read of a local: a pending task that modifies it forbids it
	/// (`REF013`; through a call into a cycle, if its parameter turns out
	/// modified).
	pub(crate) fn task_read(&mut self, n: NodeId, symbol: SymbolId) {
		if self.body.flow.tasks.is_empty() {
			return;
		}
		let pending = self.body.flow.tasks.clone();
		for start in pending {
			let Some(borrow) = self.tasks.borrows.get(&start) else {
				continue;
			};
			let designates = |place: &PlaceId| self.place_symbol(*place) == Some(symbol);
			let modified = borrow.writes.iter().any(designates);
			let cycle: Vec<CycleParameter> = (borrow.cycle.iter())
				.filter(|argument| designates(&argument.place))
				.map(|argument| argument.parameter)
				.collect();
			if !modified && cycle.is_empty() {
				continue;
			}
			let name = self.tree.text(n.index()).to_string();
			let task = self.task_label(start);
			let message = format!(
				"`{name}` is modified by {task}, which may still run: await it (or cancel it) first"
			);
			for parameter in cycle {
				let diagnostic = self.diagnostic(&REF013, n, message.clone());
				let condition = Some(Condition::Cycle(parameter, ResultBorrow::Modifies));
				self.report_when(None, diagnostic, condition);
			}
			if modified {
				let diagnostic = self.diagnostic(&REF013, n, message);
				self.report_flow(diagnostic);
				return;
			}
		}
	}

	/// Whether the task `n` gives is fresh (A11): made in the function's own
	/// flow (`start`, a `let` of one, a block, `if` or loop value, a direct
	/// call of a function whose result is fresh) and reached by no `cancel()`
	/// of the flow. Every other task is received: it may have been cancelled.
	fn fresh_task(&mut self, n: NodeId) -> bool {
		let n = self.strip_groups(n);
		match self.view(n) {
			View::Start(_) => true,
			View::Name(_) => match self.a.resolution(n) {
				// a local of the code around: its flow's cancels are not this one's
				Resolution::Local(symbol)
					if !self.body.flow.cancelled.contains(&symbol)
						&& !self.is_outer_value(symbol) =>
				{
					let data = self.a.symbols.symbol(symbol);
					match (data.kind, self.view(data.decl_node)) {
						(
							SymbolKind::Let,
							View::Declaration {
								value: Some(value), ..
							},
						) => self.fresh_task(value),
						_ => false,
					}
				}
				_ => false,
			},
			View::Do(body) => self.fresh_task(body),
			View::Block { statements } => {
				statements.last().is_some_and(|last| self.fresh_task(last))
			}
			View::If {
				then_body,
				else_body: Some(else_body),
				..
			} => self.fresh_task(then_body) && self.fresh_task(else_body),
			// the value of an awaited call; that of a task's task is received
			View::Await(operand) => {
				(self.a.awaits.get(&n)).is_some_and(|info| info.kind != AwaitKind::Task)
					&& matches!(self.view(self.strip_groups(operand)), View::Call { .. })
					&& self.fresh_task(operand)
			}
			View::Call { callee, .. } => match self.builtin_path(n, callee) {
				// the task and pool built-ins make a task; a collection's hand one back
				Some(path) => path.starts_with("Task") || path.starts_with("WorkerPool"),
				None => {
					let ty = self.optional_callable_type(callee);
					self.signature_of(ty).is_some_and(|sig| {
						sig.fresh && matches!(self.s.types.kind(sig.ret), TypeKind::Task(..))
					}) && self.direct_reference_callee(callee)
				}
			},
			_ => self.a.loop_results.get(&n).cloned().is_some_and(|breaks| {
				!breaks.is_empty() && breaks.into_iter().all(|value| self.fresh_task(value))
			}),
		}
	}

	/// The value of a function: a task it returns can't use the function's
	/// locals, which are destroyed when it returns (`CONC018`); the
	/// parameters it borrows are the function's fact (`result_borrows`).
	pub(super) fn task_returned(&mut self, value: NodeId) {
		if matches!(self.s.types.kind(self.type_of(value)), TypeKind::Task(..)) {
			let fresh = self.fresh_task(value);
			if let Some(cx) = self.body.functions.last_mut() {
				cx.ref_fresh &= fresh;
			}
		}
		if let Some(scope) = self.body.functions.last().map(|cx| cx.scope) {
			self.hold_tasks(value, None, false);
			self.task_leaves(value, scope, Exit::Function);
		}
	}

	/// A task stored into `places` (an assignment, a built-in that keeps its
	/// argument): what it borrows must outlive the destination. A value
	/// declared in the destination's own scope is destroyed after it (in the
	/// reverse order, while no task runs), one declared in a scope inside it
	/// before; a destination outside the function outlives its locals and
	/// its parameters. A local holds the tasks stored into it.
	pub(crate) fn task_stored(&mut self, value: NodeId, places: &[PlaceId]) {
		if !self.s.types.may_carry_task(self.type_of(value)) {
			return;
		}
		let roots: Vec<SymbolId> = (places.iter())
			.filter_map(|&place| self.place_symbol(place))
			.collect();
		// without a root (a temporary guard, a channel a call returns), kept anywhere
		if roots.is_empty()
			&& let Some(outside) = self.outside_scope()
		{
			self.hold_tasks(value, None, false);
			self.task_leaves(value, outside, Exit::Kept);
		}
		for root in roots {
			self.hold_stored(value, root);
			let declared = self.a.symbols.symbol(root);
			if self.s.types.may_carry_task(declared.ty) {
				let starts = self.task_starts(value);
				self.tasks.assigned.entry(root).or_default().extend(starts);
			}
			let inside = match self.stores_outside(root) {
				false => self.scope_inside(declared.scope),
				true => self.outside_scope(),
			};
			if let Some(inside) = inside {
				self.task_leaves(value, inside, Exit::Store(root));
			}
		}
	}

	/// The scope a task stored outside the function leaves: the function's;
	/// at the top level, the one inside the module's.
	fn outside_scope(&self) -> Option<ScopeId> {
		let module = |id: &ScopeId| self.a.symbols.scope(*id).kind == ScopeKind::Module;
		(self.body.functions.last().map(|cx| cx.scope))
			.or_else(|| self.scope_inside(self.scope_chain(self.body.scope).find(module)?))
	}

	/// Whether a store into `root` reaches a value outside the function: not a local's, or through a
	/// reference or a shared handle (a guard, a channel's copy), whose copies aren't followed.
	fn stores_outside(&self, root: SymbolId) -> bool {
		!self.is_function_local(root)
			|| (self.s.types).may_share_storage(self.a.symbols.symbol(root).ty)
	}

	/// A value that may carry a task leaves `scope` (decision E3l): a value
	/// its tasks borrow that is declared in `scope` is destroyed while they
	/// may still run (`CONC018`). At a function's exit, a parameter of the
	/// function it borrows is recorded (`result_borrows`; through a call of a cycle, an
	/// edge from the callee's parameter); stored outside the function, it may
	/// be destroyed before the destination.
	fn task_leaves(&mut self, value: NodeId, scope: ScopeId, exit: Exit) {
		if !self.s.types.may_carry_task(self.type_of(value)) {
			return;
		}
		let function = self.body.functions.last().map(|cx| cx.scope);
		for start in self.task_starts(value) {
			let Some(borrow) = self.tasks.borrows.get(&start) else {
				continue;
			};
			// what it uses: through a call into a cycle, with the callee's parameter
			let reads = (borrow.reads.iter()).filter(|place| !borrow.copied.contains(place));
			let used: Vec<(PlaceId, ResultBorrow, Option<CycleParameter>)> = (reads)
				.map(|&place| (place, ResultBorrow::Reads, None))
				.chain(
					borrow
						.writes
						.iter()
						.map(|&place| (place, ResultBorrow::Modifies, None)),
				)
				.chain(borrow.cycle.iter().map(|argument| {
					(
						argument.place,
						ResultBorrow::Modifies,
						Some(argument.parameter),
					)
				}))
				.collect();
			let provided = borrow.provided;
			let mut dying: Vec<(SymbolId, Option<CycleParameter>)> = Vec::new();
			for (place, used, condition) in used {
				let Some(symbol) = self.place_symbol(place) else {
					continue;
				};
				let data = self.a.symbols.symbol(symbol);
				let parameter = Some(data.scope) == function
					&& matches!(
						data.kind,
						SymbolKind::Parameter { .. } | SymbolKind::SelfParameter
					);
				if parameter && exit == Exit::Function {
					match condition {
						Some((callee, low)) => self.tasks.cycle_edges.push((callee, symbol, low)),
						None => {
							let recorded = self.result_borrows.entry(symbol).or_insert(used);
							*recorded = (*recorded).max(used);
						}
					}
				} else if self.is_local_of(symbol, scope)
					|| (parameter
						&& match exit {
							Exit::Store(root) => self.stores_outside(root),
							exit => exit == Exit::Kept,
						})
					// out of the function, over a capture: the facts speak of
					// parameters only
					|| (Some(scope) == function && self.is_capture(symbol))
				{
					dying.push((symbol, condition));
				}
			}
			if dying.is_empty() && provided && exit == Exit::Function {
				let message = format!(
					"this task outlives a value it uses: a provided requirement, destroyed when the function returns; {OWNED_TASK_VALUES}"
				);
				self.refuse_escape(start, start, message, None);
			}
			// every value it may use: one condition doesn't stand for another
			for (symbol, condition) in dying {
				let (destroyed, fix) = match exit {
					_ if self.is_capture(symbol) => (
						"with the code around this function (a capture)".into(),
						"give it to the function as a parameter, or start the task where it is declared",
					),
					Exit::Function => ("when the function returns".into(), OWNED_TASK_VALUES),
					Exit::Kept => (
						"while what the task is given to may keep it anywhere".into(),
						OWNED_TASK_VALUES,
					),
					Exit::Block => ("at the end of its block".into(), AWAIT_IN_BLOCK),
					Exit::Store(root) => (
						format!(
							"before the task stored through `{}`",
							self.symbol_name(root)
						),
						AWAIT_BEFORE_STORE,
					),
				};
				let name = self.symbol_name(symbol);
				let message = format!(
					"this task outlives a value it uses: `{name}`, destroyed {destroyed}; {fix}"
				);
				self.refuse_escape(start, start, message, condition);
			}
		}
	}

	/// `break value` of a task: it leaves the scopes inside the loop's.
	pub(super) fn task_breaks(&mut self, value: NodeId) {
		let Some((outer, node)) = self.body.loops.last().map(|cx| (cx.scope, cx.node)) else {
			return;
		};
		self.hold_tasks(value, self.arrival(node, Some(outer)), false);
		if let Some(inside) = self.scope_inside(outer) {
			self.task_leaves(self.strip_groups(value), inside, Exit::Block);
		}
	}

	/// The scope inside `outer` that holds the current one (`None`: the
	/// current one is `outer`, or not inside it).
	fn scope_inside(&self, outer: ScopeId) -> Option<ScopeId> {
		let mut current = self.body.scope;
		loop {
			let parent = self.a.symbols.scope(current).parent?;
			if parent == outer {
				return Some(current);
			}
			current = parent;
		}
	}

	/// Whether a symbol is a local of the function being walked (everything
	/// is, at the top level).
	pub(crate) fn is_function_local(&self, symbol: SymbolId) -> bool {
		match self.body.functions.last() {
			Some(cx) => self.is_local_of(symbol, cx.scope),
			None => true,
		}
	}

	/// Whether a symbol is a value of a scope around the function being
	/// walked (a local or a parameter it captures, a local of a block of the
	/// top level): not a module value.
	fn is_capture(&self, symbol: SymbolId) -> bool {
		let scope = self.a.symbols.symbol(symbol).scope;
		matches!(
			self.a.symbols.scope(scope).kind,
			ScopeKind::Block | ScopeKind::Function
		) && (self.body.functions.last())
			.is_some_and(|cx| self.scope_chain(cx.scope).skip(1).any(|id| id == scope))
	}

	/// Whether a symbol is a local of the function whose scope is `scope`
	/// (not a parameter, nor a module-level value).
	fn is_local_of(&self, symbol: SymbolId, scope: crate::ids::ScopeId) -> bool {
		let data = self.a.symbols.symbol(symbol);
		if matches!(
			data.kind,
			SymbolKind::Parameter { .. }
				| SymbolKind::SelfParameter
				| SymbolKind::Requirement { .. }
				| SymbolKind::Function
				| SymbolKind::Type
				| SymbolKind::Namespace
		) {
			return false;
		}
		let mut current = Some(data.scope);
		while let Some(id) = current {
			if id == scope {
				return true;
			}
			let scope_data = self.a.symbols.scope(id);
			if matches!(scope_data.kind, ScopeKind::Module | ScopeKind::Namespace) {
				return false;
			}
			current = scope_data.parent;
		}
		false
	}

	/// `CONC019`: a worker's handle stopped while a started call is pending.
	fn check_worker_stop(&mut self, n: NodeId, callee: NodeId) {
		let View::Access { target, .. } = self.view(self.strip_groups(callee)) else {
			return;
		};
		let Some(handle) = self.read_local(target) else {
			return;
		};
		let pending = self.body.flow.tasks.clone();
		for start in pending {
			let uses = self.tasks.borrows.get(&start).is_some_and(|borrow| {
				borrow
					.reads
					.iter()
					.any(|&place| self.place_symbol(place) == Some(handle))
			});
			if uses && self.reported_once.insert((n, CONC019.id)) {
				let task = self.task_label(start);
				let message = format!(
					"the worker is used by {task}, a call that may still be pending: await it (or cancel it) before stopping the worker"
				);
				let diagnostic = self.diagnostic(&CONC019, n, message);
				self.report_flow(diagnostic);
				return;
			}
		}
	}

	/// `CONC019`: `start worker.method()` of a method that `mutates self` on
	/// a handle that isn't `mutable`.
	fn check_worker_start(&mut self, n: NodeId, call: NodeId) {
		let View::Call { callee, .. } = self.view(call) else {
			return;
		};
		let callee = self.strip_groups(callee);
		let View::Access { target, .. } = self.view(callee) else {
			return;
		};
		if !matches!(
			self.s.types.kind(self.type_of(self.strip_groups(target))),
			TypeKind::Sync(SyncKind::Worker, _)
		) {
			return;
		}
		let Some(handle) = self.read_local(target) else {
			return;
		};
		if self.a.symbols.symbol(handle).kind.is_assignable() {
			return;
		}
		let mutates = self
			.signature_of(self.type_of(callee))
			.is_some_and(|sig| sig.effects != crate::ids::EffectSetId::EMPTY);
		if mutates && self.reported_once.insert((n, CONC019.id)) {
			let diagnostic = self.diagnostic(
				&CONC019,
				n,
				"this worker method `mutates self`, so the worker's handle must be `mutable`: declare it with `mutable`",
			);
			self.report(diagnostic);
		}
	}
}

/// What a kept task uses until it ends.
#[derive(Clone, Debug, Default)]
pub(crate) struct Borrow {
	/// The places it reads (its arguments, the locals a `start do` uses).
	reads: Vec<PlaceId>,
	/// The places its effects change.
	writes: Vec<PlaceId>,
	/// It gets a requirement from a `provide` of the code around it.
	provided: bool,
	/// The places of its loaded arguments (numbers…), copied when it
	/// starts: read until it ends, but they can't die before it.
	copied: Vec<PlaceId>,
	/// A call into a cycle not yet settled: the arguments it may use.
	cycle: Vec<CycleArgument>,
	/// The longest-lived value that may hold it: its borrows end with it.
	holder: Holder,
}

/// What holds a kept task (`Walker::hold_tasks`); it only rises.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Holder {
	/// Nothing yet (a temporary given to a call): it never ends by scope.
	#[default]
	Unplaced,
	/// A value declared in this scope: it ends with the scope.
	Scope(ScopeId),
	/// A value outside the function (a parameter, a module value, the
	/// function's result).
	Outside,
}

/// The fixes of `CONC018` at each exit (`Walker::task_leaves`).
const OWNED_TASK_VALUES: &str =
	"give the task values it owns (`start do { … }` declaring them), or copies";
const AWAIT_IN_BLOCK: &str =
	"await the task inside the block, or declare what it uses outside the block";
const AWAIT_BEFORE_STORE: &str =
	"await the task before, or declare what it uses where the task is stored";

/// A parameter of a function of a cycle not yet settled, and where the
/// cycle settles (a position in `Walker::walking_functions`).
type CycleParameter = (SymbolId, usize);

/// An argument of a call into a cycle of functions not yet settled (E3l):
/// the call's task uses it if the callee's parameter turns out used.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CycleArgument {
	place: PlaceId,
	/// The callee's parameter, and where its cycle settles.
	parameter: CycleParameter,
}

/// What a conditional diagnostic waits for.
pub(crate) enum Condition {
	/// A parameter of a cycle used at least so much
	/// (`Walker::finish_result_borrows`).
	Cycle(CycleParameter, ResultBorrow),
	/// A reference read after a flush point: an effect of a `watch` block
	/// of the file reaches it (`Walker::finish_flushed_references`).
	Flushed(SymbolId, crate::ids::RefStateId),
	/// A flush point in a loop over a collection: an effect of a `watch`
	/// block of the file changes it (`REF012`, the same).
	Iterated(PlaceId),
}

/// A diagnostic that holds once its condition does, reported once per `key`.
pub(crate) struct Conditional {
	condition: Condition,
	/// Reported once per key; a flow diagnostic has none.
	key: Option<(NodeId, &'static str)>,
	/// The open flow round of its body that made it (`None`: none).
	round: Option<u32>,
	diagnostic: crate::diagnostics::Diagnostic,
}

/// Where a task value leaves a scope (`Walker::task_leaves`).
#[derive(Copy, Clone, PartialEq, Eq)]
enum Exit {
	/// A function's value or `return`.
	Function,
	/// A block's value.
	Block,
	/// A store into a place of this root.
	Store(SymbolId),
	/// Given to what may keep it anywhere: an argument of a function value,
	/// a store into a destination without a root.
	Kept,
}

impl Walker<'_> {
	/// The fix of `await try operand` (`E-ERR-8`): `try` moved before
	/// `await`. Only where it is certain: the operand is a call whose
	/// result is not and may not be a `Task` (its analysed type, and the
	/// declared return of its function: a type parameter may be one), since
	/// `try await f()` would then give the task, outside the operand of a
	/// `catch` (which may handle the error instead), and not in a pair
	/// holding another `await` (`await try await f()`), whose order one swap
	/// doesn't prove.
	fn order_fix(&self, awaited: NodeId, keyword: NodeId, operand: NodeId) -> Option<Fix> {
		let call = self.strip_groups(operand);
		let View::Call { callee, .. } = self.view(call) else {
			return None;
		};
		let may_be_task = |ty: TypeId| {
			self.s.types.is_recovering(ty)
				|| matches!(
					self.s.types.kind(ty),
					TypeKind::Task(..) | TypeKind::Param(_) | TypeKind::ImplicitParam(..)
				)
		};
		let async_task_factory = may_be_task(self.type_of(call))
			|| match self.s.types.kind(self.type_of(callee)) {
				TypeKind::Function(signature) => may_be_task(self.s.types.sig(signature).ret),
				_ => true,
			};
		if async_task_factory || self.inside_catch() || self.is_awaited_try_operand(awaited) {
			return None;
		}
		let start = self.span(awaited).start;
		Some(Fix {
			title: "Write `try` before `await`".to_string(),
			edits: vec![
				self.edit(SourceSpan::new(start, start), "try "),
				self.edit(self.keyword_removal(self.span(keyword).start), ""),
			],
		})
	}

	/// Whether an `await` is the operand of a `try` that is awaited
	/// (`await try await f()`): the outer pair is an `E-ERR-8` too.
	fn is_awaited_try_operand(&self, awaited: NodeId) -> bool {
		let outer = |node: NodeId| {
			let mut current = self.parent(node)?;
			while let View::Group(_) = self.view(current) {
				current = self.parent(current)?;
			}
			Some(current)
		};
		outer(awaited).is_some_and(|keyword| {
			matches!(self.view(keyword), View::Try(_))
				&& outer(keyword).is_some_and(|node| matches!(self.view(node), View::Await(_)))
		})
	}

	/// The span of the keyword `try` at `start` with the horizontal space
	/// after it, or before it when a line break or a comment follows: the
	/// comments, line breaks and indentation stay.
	fn keyword_removal(&self, start: u32) -> SourceSpan {
		let source = self.tree.source.as_bytes();
		let end = start as usize + "try".len();
		let horizontal = |byte: &u8| *byte == b' ' || *byte == b'\t';
		let after = source[end..]
			.iter()
			.take_while(|byte| horizontal(byte))
			.count();
		let next = &source[end + after..];
		let line_end = next.is_empty() || next.starts_with(b"\n") || next.starts_with(b"\r");
		let before = source[..start as usize]
			.iter()
			.rev()
			.take_while(|byte| horizontal(byte))
			.count();
		// the indentation of a line starting with `try` stays
		let indented = matches!(source[..start as usize - before].last(), None | Some(b'\n'));
		if (line_end || next.starts_with(b"--")) && !indented {
			SourceSpan::new(start - before as u32, end as u32)
		} else if line_end {
			SourceSpan::new(start, end as u32)
		} else {
			SourceSpan::new(start, (end + after) as u32)
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn merging_keeps_the_chain_of_the_targets_removed() {
		let mut callee = AsyncSummary::default();
		block(&mut callee, TargetSet::NATIVE, || "lock".to_string());
		callee.suspends = true;
		let mut caller = AsyncSummary::default();
		merge(&mut caller, &callee, Mode::Awaited, "load", true);
		assert!(caller.suspends);
		assert_eq!(caller.blocking, TargetSet::NATIVE);
		assert_eq!(caller.chain(TargetSet::WEB), Some("load → lock"));
		let mut blocking = AsyncSummary::default();
		merge(&mut blocking, &callee, Mode::Blocking, "load", false);
		assert!(!blocking.suspends);
	}

	fn summary_of(session: &crate::Session, file: crate::ids::FileId, name: &str) -> AsyncSummary {
		let analysis = session.analysis(file);
		let declaration = analysis
			.functions
			.iter()
			.find_map(|(&key, info)| {
				let symbol = info.symbol?;
				let text = session
					.types()
					.syms
					.resolve(analysis.symbols.symbol(symbol).name);
				(text == name && Some(key) == info.declaration).then_some(key)
			})
			.expect("a function");
		analysis.async_summaries[&declaration].clone()
	}

	/// The mode of a standalone program, with its reason and diagnostic codes.
	fn mode(source: &str, configured: Option<bool>) -> (bool, String, Vec<&'static str>) {
		let mut session = crate::Session::new();
		session.set_source("main", std::sync::Arc::from(source));
		let mut program = session.analyze_program("main").expect("a program");
		session.configure_asynchronous(&mut program, configured, false);
		let entry = program.entry.expect("an entry");
		let codes = session
			.diagnostics(entry)
			.iter()
			.map(|diagnostic| diagnostic.code.id)
			.collect();
		(program.asynchronous, program.asynchronous_reason, codes)
	}

	#[test]
	fn the_mode_is_detected_from_the_entry() {
		// nothing async
		let (on, reason, codes) = mode("console.log(\"hello\")\n", None);
		assert!(!on, "{reason}");
		assert!(codes.is_empty(), "{codes:?}");
		// `start` alone: deferred start changes the output order
		let (on, reason, _) = mode(
			"function work = () => console.log(\"work\")\nstart work()\n",
			None,
		);
		assert!(on);
		assert!(reason.contains("starts a task"), "{reason}");
		// an awaited function that can't suspend is a plain call
		let (on, reason, codes) = mode(
			"async function work = (): Integer => 1\nlet value = await work()\n",
			None,
		);
		assert!(!on, "{reason}");
		assert!(codes.is_empty(), "{codes:?}");
		// an `async` entry function that never waits
		let (on, _, _) = mode(
			"export async function = () => console.log(\"main\")\n",
			None,
		);
		assert!(!on);
		// a suspending await, through a function
		let (on, reason, _) = mode(
			"use { sleep } = std.time\nasync function pause = () => await sleep(1)\nawait pause()\n",
			None,
		);
		assert!(on);
		assert!(
			reason.contains("awaits `pause`, which awaits `sleep`"),
			"{reason}"
		);
		// forced off while the program starts tasks: WCONC001
		let (on, reason, codes) = mode(
			"function work = () => console.log(\"work\")\nstart work()\n",
			Some(false),
		);
		assert!(!on);
		assert!(reason.starts_with("off"), "{reason}");
		assert_eq!(codes, ["WCONC001"]);
		// forced on
		let (on, _, codes) = mode("console.log(\"hello\")\n", Some(true));
		assert!(on);
		assert!(codes.is_empty());
	}

	#[test]
	fn the_side_tables_describe_awaits_and_starts() {
		let source = "async function work = (): Integer => 1\nuse { sleep } = std.time\nasync function main = () => {\n\tlet task = start work()\n\tlet value = await task\n\tlet direct = await work()\n\tawait sleep(1)\n\tstart do {\n\t\tconsole.log(\"{value} {direct}\")\n\t}\n}\nfunction plain = () => main()\n";
		let (session, file) = crate::session::analyze_source(source);
		assert!(
			session.diagnostics(file).is_empty(),
			"{:?}",
			session.diagnostics(file)
		);
		let analysis = session.analysis(file);
		let mut kinds: Vec<(AwaitKind, bool)> = analysis
			.awaits
			.values()
			.map(|info| (info.kind.clone(), info.suspends))
			.collect();
		kinds.sort_by_key(|(kind, _)| format!("{kind:?}"));
		assert_eq!(
			kinds,
			[
				(AwaitKind::Call, false),
				(AwaitKind::Primitive("sleep"), true),
				(AwaitKind::Task, true),
			]
		);
		let mut detached: Vec<(bool, bool)> = analysis
			.starts
			.values()
			.map(|info| (info.detached, info.block.is_some()))
			.collect();
		detached.sort();
		assert_eq!(detached, [(false, false), (true, true)]);
		let work = summary_of(&session, file, "work");
		assert!(!work.suspends && !work.starts);
		assert_eq!(work.blocking, TargetSet::all());
		let main = summary_of(&session, file, "main");
		assert!(main.suspends && main.starts);
		assert_eq!(
			main.blocking,
			TargetSet::NATIVE | TargetSet::BUN | TargetSet::NODE
		);
		// a function that isn't async never suspends, but starts what it calls
		let plain = summary_of(&session, file, "plain");
		assert!(!plain.suspends && plain.starts);
		// the interface publishes them, and its hash depends on them
		let interface = &session.source_file(file).interface;
		assert!(
			interface
				.async_summaries
				.values()
				.any(|summary| summary.suspends)
		);
		let mut changed = interface.clone();
		let hash = interface.hash(session.types());
		for summary in changed.async_summaries.values_mut() {
			summary.suspends = false;
		}
		assert_ne!(changed.hash(session.types()), hash);
	}
}
