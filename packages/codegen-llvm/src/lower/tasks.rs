//! Async natively (`design/async.md` §3, steps N1 and N2): `await`, `start`,
//! `start do`, tasks, `Task.all/any/settled`, `Task.yield`, `sleep`, and the
//! waits of mutexes and channels. The runtime part (the executor, the
//! timers, the lines of waiting tasks) is the "tasks and the event loop"
//! section of `runtime/fa_runtime.c`.
//!
//! - **Asynchronous mode** (`Program::asynchronous`, [`Tasks::asynchronous`]):
//!   off, the whole program is one blocking call (no coroutine, no
//!   executor): `start` runs the task to its end and gives a *finished
//!   block*, `await` reads it, `Task.yield()` does nothing, `sleep` sleeps.
//! - **Async instances**: a function awaited or started from an async
//!   instance gets a second LLVM function, `fa.<name>.async(params…, i32
//!   mode) -> ptr`, an LLVM switched-resume coroutine (`presplitcoroutine`)
//!   whose body is the same lowering as the synchronous instance's. Its
//!   frame comes from `fa_alloc(llvm.coro.size)`; its promise, aligned on
//!   16 bytes so that it is at 16 bytes in the frame on every target, is a
//!   `FaTask` header followed by the result (what the synchronous instance
//!   returns). `mode` bit 0: a started task waits at an initial suspension
//!   for its first turn; bit 1: a detached task owns its parameters.
//! - **Suspension points**: each has a destroy edge, which cancels the wait
//!   (a timer, a place in a line), then drops what the cleanup stack holds
//!   (`ownership.rs`), then frees the frame: dropping a task that isn't done
//!   cancels it at its suspension point.
//! - **`await f()`** of a function that may suspend, in an async instance:
//!   its async instance runs at once (`mode` 0); when its frame is done
//!   (`llvm.coro.done`) its result is read without the executor, else the
//!   caller waits for it (`fa_task_await`, its end resumes the caller
//!   through the trampoline). Elsewhere, and for a function that can't
//!   suspend, `await` is a plain call.
//! - **`start f()`**: the async instance at its initial suspension, queued
//!   (`fa_task_spawn`); detached (a statement), it owns copies of its
//!   arguments and the executor frees it. In a blocking call (the
//!   synchronous instance of an `async` function, or asynchronous mode
//!   off) the synchronous instance runs and the task is a finished block;
//!   in a function that isn't `async`, the thread's blocking depth decides.
//! - **The coop budget** (A2): every iteration of a loop of an async
//!   instance spends a unit (one load, a decrement, a branch); when it is
//!   spent and the turn lasted more than 2 ms, the task goes to the tail of
//!   the ready queue.

use fa_analyzer::analysis::{Argument, AwaitKind, CallInfo, Callee, NodeFlags, StartInfo};
use fa_analyzer::ids::{FileId, NodeId, SymbolId, TypeId};
use fa_analyzer::modules::ResultBorrow;
use fa_analyzer::symbols::SymbolKind;
use fa_analyzer::syntax::View;
use fa_analyzer::types::TypeKind;
use inkwell::IntPredicate;
use inkwell::basic_block::BasicBlock;
use inkwell::intrinsics::Intrinsic;
use inkwell::module::Linkage;
use inkwell::types::{BasicMetadataTypeEnum, BasicTypeEnum, StructType};
use inkwell::values::{
	AsValueRef, BasicMetadataValueEnum, BasicValue, BasicValueEnum, FunctionValue, IntValue,
	PointerValue,
};
use llvm_sys::core::{
	LLVMBuildCall2, LLVMConstNull, LLVMGlobalGetValueType, LLVMTokenTypeInContext,
};
use llvm_sys::prelude::LLVMValueRef;
use rustc_hash::FxHashMap;

use crate::error::Error;
use crate::lower::ownership::Cleanup;
use crate::lower::references::{ViewMember, WriteBack};
use crate::lower::values::{IntRepr, Repr, Scalar, Val};
use crate::lower::{FAST_CALLING_CONVENTION, Function, Lowering, Slot};
use crate::target::Target;

/// Where the promise (the `FaTask` header) is in a frame (`TASK_AT`).
const TASK_AT: u64 = 16;
/// The alignment of a promise: the same for `llvm.coro.id` and the frame.
const PROMISE_ALIGN: u32 = 16;
/// `TASK_RUNNING`, `TASK_DONE`, `TASK_RESULT` of the runtime.
const STATE_RUNNING: u64 = 4;
const STATE_DONE: u64 = 3;
const FLAG_RESULT: u64 = 2;
/// The words of a wait (`FaWait`) and of a join node (`FaJoin`).
pub(super) const WAIT_WORDS: u32 = 16;
const JOIN_WORDS: u32 = 8;
/// The results of `fa_*_async` and the statuses of a wait.
pub(super) const AWAIT_READY: u64 = 0;
const AWAIT_CLOSED: u64 = 3;
const WAIT_DONE: u64 = 1;
/// The bits of the `mode` of an async instance.
const MODE_LAZY: u64 = 1;
pub(super) const MODE_OWNS: u64 = 2;
/// A started task its starter doesn't await at once: the boxes of the
/// union arguments it borrows are copied for it (`initial_suspend`).
pub(super) const MODE_STARTED: u64 = 4;
/// A task awaited at once (A15) that is not a direct call: its end flushes.
const MODE_TASK: u64 = 8;
/// A started task lent a value or a converted view from its starter's frame
/// (`argument_place`), or a function value converted for it
/// (`lend_converted`): it copies the parameters it reads before its first
/// turn (`initial_suspend`).
const MODE_VIEWS: u64 = 16;

/// The async state of a lowering.
#[derive(Default)]
pub(crate) struct Tasks<'ctx> {
	/// The program runs in asynchronous mode (`Program::asynchronous`).
	pub(crate) asynchronous: bool,
	/// Dev profile: the event loop warns about long turns, and suspension
	/// points record where they are.
	pub(crate) dev: bool,
	/// The async instances, by the synchronous instance's function.
	instances: FxHashMap<FunctionValue<'ctx>, AsyncInstance<'ctx>>,
	/// The async instances to lower, by their synchronous function.
	pending: Vec<FunctionValue<'ctx>>,
	/// The async instance being lowered.
	lowering: Option<AsyncInstance<'ctx>>,
	/// The calls to lower as awaited or started calls.
	call_modes: FxHashMap<NodeId, CallMode>,
	/// The started calls that lent a value or a view (`MODE_VIEWS`).
	pub(crate) views: rustc_hash::FxHashSet<NodeId>,
	/// By argument (a receiver by call), whether the callee
	/// may hand back a task reading it (`hands_back_parameter`) and
	/// doesn't copy what it is lent.
	pub(crate) hands_back: FxHashMap<NodeId, ResultBorrow>,
	/// The `Task.all`, `Task.any` and `Task.settled` coroutines made.
	joins: FxHashMap<String, FunctionValue<'ctx>>,
	/// The destroy functions of finished blocks, by result shape.
	finished: FxHashMap<String, FunctionValue<'ctx>>,
	/// The exit code of the entry function, set by the top level's coroutine.
	exit_status: Option<PointerValue<'ctx>>,
	/// The operand of an `await` lowered next, a task-returning expression
	/// that runs at once (A15).
	immediate: Option<NodeId>,
	/// The literal of a worker whose state is being built (`worker_literal`).
	worker_state: Option<NodeId>,
	/// The awaited calls lowered as plain calls (the callee can't
	/// suspend): not blocking calls (`blocking_starter`).
	awaited_plain: rustc_hash::FxHashSet<NodeId>,
}

/// An async instance of a function.
#[derive(Clone)]
struct AsyncInstance<'ctx> {
	function: Function<'ctx>,
	file: FileId,
	key: NodeId,
	/// Its loops spend the coop budget (an `async` function: A2).
	coop: bool,
	/// For the dev profile's messages.
	name: String,
}

/// How a call is lowered by [`Lowering::task_call`].
#[derive(Copy, Clone, Debug)]
enum CallMode {
	/// Awaited in an async instance: its async instance, then the await.
	Await,
	/// Started: a task of this type. `immediate`: awaited right away (A15),
	/// so it runs at once and isn't queued.
	Start {
		detached: bool,
		immediate: bool,
		task: TypeId,
	},
}

/// What [`Lowering::task_call`] made of a call.
pub(crate) enum TaskCall<'ctx> {
	/// A task (or nothing, for a detached task): the value of the call.
	Task(Val<'ctx>),
	/// The result of an awaited call, as the synchronous instance returns it.
	Result(Option<BasicValueEnum<'ctx>>),
}

/// What the function being lowered is, for tasks.
#[derive(Clone, Default)]
pub(crate) enum FrameTask<'ctx> {
	/// A function that isn't `async`: in an asynchronous program, `start`
	/// checks the thread's blocking depth.
	#[default]
	Plain,
	/// The synchronous instance of an `async` function: a blocking call,
	/// where `start` runs the task to its end. `counted`: it raised the
	/// blocking depth, lowered at its returns.
	Blocking { counted: bool },
	/// An async instance, or the top level of an asynchronous program.
	Coroutine(Coroutine<'ctx>),
}

/// A coroutine being lowered.
#[derive(Clone)]
pub(crate) struct Coroutine<'ctx> {
	/// The frame (`llvm.coro.begin`).
	pub(super) handle: PointerValue<'ctx>,
	/// The promise (an alloca given to `llvm.coro.id`) and its type.
	promise: PointerValue<'ctx>,
	promise_type: StructType<'ctx>,
	/// The result, as the synchronous instance returns it.
	ret: Repr,
	throws: bool,
	/// The end of the task: its final suspension.
	finish: BasicBlock<'ctx>,
	/// Frees the frame, then goes to `end`.
	cleanup: BasicBlock<'ctx>,
	/// `llvm.coro.end`, then returns the frame.
	end: BasicBlock<'ctx>,
	/// The `mode` parameter.
	mode: IntValue<'ctx>,
	/// Its loops spend the coop budget.
	coop: bool,
	/// The top level of the program (its end stores the exit code).
	top: bool,
	/// Its name, for the dev profile's messages.
	name: String,
	/// The environments of the callbacks it borrows its locals to
	/// (`build_environment`): ended at `finish`, after every suspension.
	environments: Vec<PointerValue<'ctx>>,
}

/// A result lends its view to a single task by a known path, or to all
/// tasks in the value when that path cannot be determined statically.
pub(crate) struct TaskProjection {
	pub(super) repr: Repr,
	path: TaskPath,
}

enum TaskPath {
	One(Vec<Option<u32>>),
	Many(NodeId),
}

/// One visitor per result layout within this instantiation. Declaring the
/// visitor before walking its fields also handles recursive collections.
struct Borrowers<'ctx> {
	at: NodeId,
	visitors: FxHashMap<Repr, FunctionValue<'ctx>>,
}

impl TaskProjection {
	pub(super) fn direct(repr: Repr) -> Self {
		Self {
			repr,
			path: TaskPath::One(Vec::new()),
		}
	}
}

impl<'ctx> Lowering<'_, 'ctx> {
	// ── the mode ──────────────────────────────────────────────────────────

	/// Sets the mode of the program (`Program::asynchronous`) and the dev
	/// profile (warnings about long turns).
	pub(crate) fn with_asynchronous(mut self, asynchronous: bool, dev: bool) -> Self {
		self.tasks.asynchronous = asynchronous;
		self.tasks.dev = dev;
		self
	}

	/// Whether the function being lowered is a coroutine.
	pub(crate) fn in_coroutine(&self) -> bool {
		matches!(self.frame().task, FrameTask::Coroutine(_))
	}

	/// Whether the function being lowered is the body of a task that isn't
	/// the top level (an async instance, a `start do`, a combinator).
	pub(crate) fn in_task_body(&self) -> bool {
		matches!(&self.frame().task, FrameTask::Coroutine(coroutine) if !coroutine.top)
	}

	pub(super) fn coroutine(&self) -> Option<Coroutine<'ctx>> {
		match &self.frame().task {
			FrameTask::Coroutine(coroutine) => Some(coroutine.clone()),
			_ => None,
		}
	}

	/// The type of what the function being lowered returns (in its
	/// promise, for a coroutine).
	pub(crate) fn raw_return_type(&self) -> Option<BasicTypeEnum<'ctx>> {
		match &self.frame().task {
			FrameTask::Coroutine(coroutine) => self.raw_type(coroutine.ret, coroutine.throws),
			_ => self.frame().function.get_type().get_return_type(),
		}
	}

	// ── LLVM's coroutine intrinsics ───────────────────────────────────────

	/// Calls an intrinsic with raw values: some take or give a `token`,
	/// which inkwell can't represent.
	fn coro_intrinsic(
		&self,
		name: &str,
		overloads: &[BasicTypeEnum<'ctx>],
		arguments: &[LLVMValueRef],
	) -> Result<LLVMValueRef, Error> {
		let declaration = Intrinsic::find(name)
			.and_then(|intrinsic| intrinsic.get_declaration(self.module, overloads))
			.ok_or_else(|| Error::Llvm(format!("no intrinsic {name}")))?;
		let mut arguments = arguments.to_vec();
		// SAFETY: the builder is positioned, and the arguments match the
		// intrinsic's signature
		Ok(unsafe {
			LLVMBuildCall2(
				self.builder.as_mut_ptr(),
				LLVMGlobalGetValueType(declaration.as_value_ref()),
				declaration.as_value_ref(),
				arguments.as_mut_ptr(),
				arguments.len() as u32,
				c"".as_ptr(),
			)
		})
	}

	fn token_none(&self) -> LLVMValueRef {
		// SAFETY: a constant of the context
		unsafe { LLVMConstNull(LLVMTokenTypeInContext(self.context.raw())) }
	}

	fn raw_bool(&self, value: bool) -> LLVMValueRef {
		self.context
			.bool_type()
			.const_int(u64::from(value), false)
			.as_value_ref()
	}

	/// `{ ptr parent, ptr next, ptr prev, i32 state, i32 flags, [4 x ptr]
	/// lending }` (`FaTask`; the lending links are the runtime's, null here).
	fn task_header_type(&self) -> StructType<'ctx> {
		let pointer = self.pointer_type();
		let i32 = self.context.i32_type();
		self.context.struct_type(
			&[
				pointer.into(),
				pointer.into(),
				pointer.into(),
				i32.into(),
				i32.into(),
				pointer.array_type(4).into(),
			],
			false,
		)
	}

	/// What a function of this result returns: its value, `{ value, ptr
	/// error }` when it throws, the error alone, or nothing.
	fn raw_type(&self, ret: Repr, throws: bool) -> Option<BasicTypeEnum<'ctx>> {
		match (ret.has_value(), throws) {
			(true, false) => Some(self.llvm_type(ret)),
			(false, false) => None,
			(true, true) => Some(
				self.context
					.struct_type(&[self.llvm_type(ret), self.pointer_type().into()], false)
					.into(),
			),
			(false, true) => Some(self.pointer_type().into()),
		}
	}

	/// The promise of a task of this result: its header, then its result,
	/// always with room for an error (null when the task can't fail), so
	/// that a `Task(T)` is a `Task(T) throws E` as it is: the same frame,
	/// read with either layout ([`Lowering::promise_raw_type`]).
	fn promise_type(&self, ret: Repr, _throws: bool) -> StructType<'ctx> {
		let fields: [BasicTypeEnum<'ctx>; 2] =
			[self.task_header_type().into(), self.promise_raw_type(ret)];
		self.context.struct_type(&fields, false)
	}

	/// The result in a promise: `{ value, error }`, or the error alone for a
	/// task without value, whether the task can fail or not.
	fn promise_raw_type(&self, ret: Repr) -> BasicTypeEnum<'ctx> {
		self.raw_type(ret, true).expect("a result with an error")
	}

	/// A raw result as a function returns it (`raw_type(ret, throws)`), as
	/// it is stored in a promise: with a null error when it can't fail.
	fn to_promise_raw(
		&self,
		builder: &inkwell::builder::Builder<'ctx>,
		raw: Option<BasicValueEnum<'ctx>>,
		ret: Repr,
		throws: bool,
	) -> Result<BasicValueEnum<'ctx>, Error> {
		let null = self.pointer_type().const_null();
		if throws {
			return Ok(raw.unwrap_or_else(|| null.into()));
		}
		if !ret.has_value() {
			return Ok(null.into());
		}
		let pair = self.promise_raw_type(ret).into_struct_type();
		let value = raw.unwrap_or_else(|| super::zero_of(self.llvm_type(ret)));
		let pair = builder.build_insert_value(pair.get_undef(), value, 0, "")?;
		Ok(builder
			.build_insert_value(pair, null, 1, "")?
			.as_basic_value_enum())
	}

	/// A result read from a promise, as a function returns it.
	fn raw_of_promise(
		&self,
		raw: BasicValueEnum<'ctx>,
		ret: Repr,
		throws: bool,
	) -> Result<Option<BasicValueEnum<'ctx>>, Error> {
		if throws {
			return Ok(Some(raw));
		}
		if !ret.has_value() {
			return Ok(None);
		}
		Ok(Some(self.builder.build_extract_value(
			raw.into_struct_value(),
			0,
			"",
		)?))
	}

	/// Loads the result of a promise, as a function returns it.
	fn load_promise_raw(
		&self,
		promise: PointerValue<'ctx>,
		ret: Repr,
		throws: bool,
	) -> Result<Option<BasicValueEnum<'ctx>>, Error> {
		let promise_type = self.promise_type(ret, throws);
		let field = self
			.builder
			.build_struct_gep(promise_type, promise, 1, "")?;
		if !throws {
			// the value alone: the error slot is never read
			if !ret.has_value() {
				return Ok(None);
			}
			let pair = self.promise_raw_type(ret).into_struct_type();
			let value = self.builder.build_struct_gep(pair, field, 0, "")?;
			return Ok(Some(self.builder.build_load(
				self.llvm_type(ret),
				value,
				"result",
			)?));
		}
		let raw = self
			.builder
			.build_load(self.promise_raw_type(ret), field, "result")?;
		self.raw_of_promise(raw, ret, throws)
	}

	/// The result of the tasks of a `Task(T) throws E` type.
	fn task_layout(&self, task: TypeId, node: NodeId) -> Result<(TypeId, Repr, bool), Error> {
		match self.types().kind(task) {
			TypeKind::Never => Ok((task, Repr::Void, false)), // the item of an empty join
			TypeKind::Task(value, error) => {
				let ret = self.repr_of(value, node.index())?;
				let ret = if ret == Repr::Never { Repr::Void } else { ret };
				Ok((value, ret, error != TypeId::NEVER))
			}
			_ => Err(self.unsupported(node.index(), "this task type")),
		}
	}

	/// The promise of a frame (or of a finished block).
	fn promise_of(&self, frame: PointerValue<'ctx>) -> Result<PointerValue<'ctx>, Error> {
		Ok(unsafe {
			self.builder.build_in_bounds_gep(
				self.context.i8_type(),
				frame,
				&[self.context.i64_type().const_int(TASK_AT, false)],
				"promise",
			)?
		})
	}

	/// A call of a runtime function with a result.
	pub(super) fn runtime_value(
		&self,
		name: &str,
		arguments: &[BasicMetadataValueEnum<'ctx>],
	) -> Result<BasicValueEnum<'ctx>, Error> {
		self.call_value(self.runtime.function(name)?, arguments)
	}

	/// A thread-local integer of the runtime (`fa_coop_budget`, `fa_blocking_depth`).
	fn runtime_global(&self, name: &str) -> Result<PointerValue<'ctx>, Error> {
		self.module
			.get_global(name)
			.map(|global| global.as_pointer_value())
			.ok_or_else(|| Error::Llvm(format!("the runtime has no `{name}`")))
	}

	/// A NUL-terminated constant string.
	fn c_string(&mut self, text: &str) -> PointerValue<'ctx> {
		let mut bytes = text.as_bytes().to_vec();
		bytes.push(0);
		self.constant_bytes(&bytes)
	}

	/// A slot of `words` 64-bit words in the frame (a wait, a join node).
	pub(super) fn words(&self, words: u32, name: &str) -> Result<PointerValue<'ctx>, Error> {
		let ty = self.context.i64_type().array_type(words);
		self.alloca_type(ty.into(), name)
	}

	// ── coroutines ────────────────────────────────────────────────────────

	/// Makes the function being lowered (whose `allocas` and first block
	/// exist, the builder in the first block) a coroutine returning its
	/// frame: `llvm.coro.id` with the promise, the frame from `fa_alloc`,
	/// `llvm.coro.begin`, the header of the task; the cleanup and end
	/// blocks. The builder stays where the body goes.
	#[allow(clippy::too_many_arguments)]
	pub(crate) fn begin_coroutine(
		&mut self,
		ret: Repr,
		throws: bool,
		mode: IntValue<'ctx>,
		coop: bool,
		top: bool,
		name: String,
	) -> Result<(), Error> {
		let function = self.frame().function;
		self.runtime
			.add_attributes(function, &["presplitcoroutine"]);
		let promise_type = self.promise_type(ret, throws);
		let promise = self.alloca_type(promise_type.into(), "promise")?;
		promise
			.as_instruction_value()
			.expect("an alloca")
			.set_alignment(PROMISE_ALIGN)
			.map_err(|error| Error::Llvm(error.to_string()))?;
		let i32 = self.context.i32_type();
		let pointer = self.pointer_type();
		let null = pointer.const_null();
		let id = self.coro_intrinsic(
			"llvm.coro.id",
			&[],
			&[
				i32.const_int(u64::from(PROMISE_ALIGN), false)
					.as_value_ref(),
				promise.as_value_ref(),
				null.as_value_ref(),
				null.as_value_ref(),
			],
		)?;
		let needed = self.coro_intrinsic("llvm.coro.alloc", &[], &[id])?;
		let entry = self.builder.get_insert_block().expect("a block");
		let allocate = self.append_block("coro_allocate");
		let begin = self.append_block("coro_begin");
		// SAFETY: `llvm.coro.alloc` gives an `i1`
		let needed = unsafe { IntValue::new(needed) };
		self.builder
			.build_conditional_branch(needed, allocate, begin)?;
		self.builder.position_at_end(allocate);
		let size = self.coro_intrinsic("llvm.coro.size", &[self.usize.into()], &[])?;
		let align = self.usize.const_int(u64::from(PROMISE_ALIGN), false);
		// SAFETY: `llvm.coro.size` gives a `usize`
		let size = unsafe { IntValue::new(size) };
		let memory = self
			.call_value(self.runtime.alloc()?, &[size.into(), align.into()])?
			.into_pointer_value();
		self.builder.build_unconditional_branch(begin)?;
		self.builder.position_at_end(begin);
		let phi = self.builder.build_phi(pointer, "memory")?;
		phi.add_incoming(&[(&null, entry), (&memory, allocate)]);
		let handle = self.coro_intrinsic(
			"llvm.coro.begin",
			&[],
			&[id, phi.as_basic_value().as_value_ref()],
		)?;
		// SAFETY: `llvm.coro.begin` gives a `ptr`
		let handle = unsafe { PointerValue::new(handle) };
		// the header: running, no parent
		let header = self.task_header_type();
		let header_value = header.const_named_struct(&[
			null.into(),
			null.into(),
			null.into(),
			i32.const_int(STATE_RUNNING, false).into(),
			i32.const_zero().into(),
			pointer.array_type(4).const_zero().into(),
		]);
		let header_pointer = self
			.builder
			.build_struct_gep(promise_type, promise, 0, "")?;
		self.builder.build_store(header_pointer, header_value)?;

		let body = self.builder.get_insert_block().expect("a block");
		let cleanup = self.append_block("coro_cleanup");
		let free = self.append_block("coro_free");
		let end = self.append_block("coro_end");
		let finish = self.append_block("coro_finish");
		self.builder.position_at_end(cleanup);
		let frame = self.coro_intrinsic("llvm.coro.free", &[], &[id, handle.as_value_ref()])?;
		// SAFETY: `llvm.coro.free` gives a `ptr`
		let frame = unsafe { PointerValue::new(frame) };
		let allocated = self.builder.build_is_not_null(frame, "")?;
		self.builder
			.build_conditional_branch(allocated, free, end)?;
		self.builder.position_at_end(free);
		let size = self.coro_intrinsic("llvm.coro.size", &[self.usize.into()], &[])?;
		// SAFETY: `llvm.coro.size` gives a `usize`
		let size = unsafe { IntValue::new(size) };
		self.builder.build_call(
			self.runtime.free()?,
			&[frame.into(), size.into(), align.into()],
			"",
		)?;
		self.builder.build_unconditional_branch(end)?;
		self.builder.position_at_end(end);
		self.coro_intrinsic(
			"llvm.coro.end",
			&[],
			&[
				handle.as_value_ref(),
				self.raw_bool(false),
				self.token_none(),
			],
		)?;
		self.builder.build_return(Some(&handle))?;
		self.builder.position_at_end(body);
		self.frame_mut().task = FrameTask::Coroutine(Coroutine {
			handle,
			promise,
			promise_type,
			ret,
			throws,
			finish,
			cleanup,
			end,
			mode,
			coop,
			top,
			name,
			environments: Vec::new(),
		});
		Ok(())
	}

	/// A borrowed environment (an alloca) whose address a function value
	/// carries: in a coroutine it must stay in the frame while the call it
	/// is given to is awaited. LLVM's frame building doesn't follow an
	/// address into an aggregate (`insertvalue`), so the coroutine's end
	/// ends its lifetime, a use after every suspension.
	pub(crate) fn keep_in_frame(&mut self, environment: PointerValue<'ctx>) {
		if let FrameTask::Coroutine(coroutine) = &mut self.frame_mut().task {
			coroutine.environments.push(environment);
		}
	}

	/// The end of the coroutine being lowered: the block every return goes
	/// to (its result in the promise) wakes what awaits the task, then
	/// suspends for the last time; the destroy edge of that suspension
	/// drops the result when nothing took it.
	pub(crate) fn end_coroutine(&mut self) -> Result<(), Error> {
		let Some(coroutine) = self.coroutine() else {
			return Ok(());
		};
		self.builder.position_at_end(coroutine.finish);
		for environment in &coroutine.environments {
			let unknown_size = self.context.i64_type().const_all_ones();
			self.coro_intrinsic(
				"llvm.lifetime.end",
				&[self.pointer_type().into()],
				&[unknown_size.as_value_ref(), environment.as_value_ref()],
			)?;
		}
		self.record_site(&format!("{}, at its end", coroutine.name))?;
		// a task that ends flushes, by a return or an error (a call doesn't)
		if self.tasks.asynchronous {
			let i32 = self.context.i32_type();
			let task = i32.const_int(MODE_LAZY | MODE_TASK, false);
			let task = self.builder.build_and(coroutine.mode, task, "")?;
			let task =
				self.builder
					.build_int_compare(IntPredicate::NE, task, i32.const_zero(), "")?;
			let flush = self.append_block("task_flush");
			let finish = self.append_block("task_finish");
			self.builder.build_conditional_branch(task, flush, finish)?;
			self.builder.position_at_end(flush);
			self.call_runtime("fa_reactive_flush", &[])?;
			self.builder.build_unconditional_branch(finish)?;
			self.builder.position_at_end(finish);
		}
		self.call_runtime("fa_task_finish", &[coroutine.handle.into()])?;
		let state = self.coro_intrinsic(
			"llvm.coro.suspend",
			&[],
			&[self.token_none(), self.raw_bool(true)],
		)?;
		// SAFETY: `llvm.coro.suspend` gives an `i8`
		let state = unsafe { IntValue::new(state) };
		let resumed = self.append_block("coro_resumed_after_end");
		let destroyed = self.append_block("coro_destroyed_after_end");
		let i8 = self.context.i8_type();
		self.builder.build_switch(
			state,
			coroutine.end,
			&[
				(i8.const_int(0, false), resumed),
				(i8.const_int(1, false), destroyed),
			],
		)?;
		self.builder.position_at_end(resumed);
		self.builder.build_unreachable()?;
		self.builder.position_at_end(destroyed);
		let result_drop = coroutine.ret.has_value() && self.needs_drop(coroutine.ret);
		if result_drop || coroutine.throws {
			let header =
				self.builder
					.build_struct_gep(coroutine.promise_type, coroutine.promise, 0, "")?;
			let promise = coroutine.promise;
			self.drop_promise_result(
				header,
				promise,
				coroutine.promise_type,
				coroutine.ret,
				coroutine.throws,
			)?;
		}
		self.builder.build_unconditional_branch(coroutine.cleanup)?;
		Ok(())
	}

	/// Drops the result in a promise unless it was taken (`TASK_RESULT`).
	fn drop_promise_result(
		&mut self,
		header: PointerValue<'ctx>,
		promise: PointerValue<'ctx>,
		promise_type: StructType<'ctx>,
		ret: Repr,
		throws: bool,
	) -> Result<(), Error> {
		let i32 = self.context.i32_type();
		let flags = self
			.builder
			.build_struct_gep(self.task_header_type(), header, 4, "")?;
		let flags = self.builder.build_load(i32, flags, "")?.into_int_value();
		let kept = self
			.builder
			.build_and(flags, i32.const_int(FLAG_RESULT, false), "")?;
		let kept = self
			.builder
			.build_int_compare(IntPredicate::NE, kept, i32.const_zero(), "")?;
		let drop = self.append_block("drop_result");
		let after = self.append_block("dropped_result");
		self.builder.build_conditional_branch(kept, drop, after)?;
		self.builder.position_at_end(drop);
		let _ = promise_type;
		if let Some(raw) = self.load_promise_raw(promise, ret, throws)? {
			self.drop_raw(raw, ret, throws)?;
		}
		self.builder.build_unconditional_branch(after)?;
		self.builder.position_at_end(after);
		Ok(())
	}

	/// Drops only the active outcome. A failed result has no value to destroy.
	fn drop_raw(&self, raw: BasicValueEnum<'ctx>, ret: Repr, throws: bool) -> Result<(), Error> {
		if !throws {
			return self.emit_drop(Val::new(ret, raw));
		}
		if !ret.has_value() {
			return self.emit_drop(Val::new(Repr::Union, raw));
		}
		let pair = raw.into_struct_value();
		let error = self
			.builder
			.build_extract_value(pair, 1, "")?
			.into_pointer_value();
		if !self.needs_drop(ret) {
			return self.emit_drop(Val::new(Repr::Union, error));
		}
		let failed = self.builder.build_is_not_null(error, "")?;
		let fail = self.append_block("drop_error");
		let succeed = self.append_block("drop_value");
		let after = self.append_block("dropped_outcome");
		self.builder
			.build_conditional_branch(failed, fail, succeed)?;
		self.builder.position_at_end(fail);
		self.emit_drop(Val::new(Repr::Union, error))?;
		self.builder.build_unconditional_branch(after)?;
		self.builder.position_at_end(succeed);
		let value = self.builder.build_extract_value(pair, 0, "")?;
		self.emit_drop(Val::new(ret, value))?;
		self.builder.build_unconditional_branch(after)?;
		self.builder.position_at_end(after);
		Ok(())
	}

	/// In dev profiles, records where the running task is (for the warning
	/// about long turns).
	fn record_site(&mut self, site: &str) -> Result<(), Error> {
		if !self.tasks.dev {
			return Ok(());
		}
		let text = self.c_string(site);
		let global = self.runtime_global("fa_turn_site")?;
		self.builder.build_store(global, text)?;
		Ok(())
	}

	/// The site of a node, for messages: `name, file:line:column`.
	fn site_of(&self, node: NodeId) -> String {
		let name = self
			.coroutine()
			.map(|coroutine| coroutine.name)
			.unwrap_or_else(|| "main".to_string());
		format!("{name}, {}", self.location(node.index()))
	}

	/// A suspension point of the coroutine being lowered. Resumed, the code
	/// goes on after it; destroyed, `on_destroy` cancels what the task
	/// waits for, then the cleanup stack is dropped and the frame freed.
	pub(super) fn suspend(
		&mut self,
		node: Option<NodeId>,
		on_destroy: impl FnOnce(&mut Self) -> Result<(), Error>,
	) -> Result<(), Error> {
		let coroutine = self.coroutine().expect("a coroutine");
		if let Some(node) = node {
			let site = self.site_of(node);
			self.record_site(&site)?;
		}
		let state = self.coro_intrinsic(
			"llvm.coro.suspend",
			&[],
			&[self.token_none(), self.raw_bool(false)],
		)?;
		// SAFETY: `llvm.coro.suspend` gives an `i8`
		let state = unsafe { IntValue::new(state) };
		let resumed = self.append_block("resumed");
		let destroyed = self.append_block("cancelled");
		let i8 = self.context.i8_type();
		self.builder.build_switch(
			state,
			coroutine.end,
			&[
				(i8.const_int(0, false), resumed),
				(i8.const_int(1, false), destroyed),
			],
		)?;
		self.builder.position_at_end(destroyed);
		on_destroy(self)?;
		self.drop_to(0)?;
		self.branch_to(coroutine.cleanup)?;
		self.builder.position_at_end(resumed);
		Ok(())
	}

	/// A detached task can still read or replace a module value. Recheck
	/// when woken, since another task can start one before our turn.
	pub(super) fn wait_for_detached(&mut self, root: PointerValue<'ctx>) -> Result<(), Error> {
		let check = self.append_block("detached");
		let wait = self.append_block("wait_for_detached");
		let done = self.append_block("drop_module_values");
		self.builder.build_unconditional_branch(check)?;
		self.builder.position_at_end(check);
		let pending = self.runtime_value("fa_wait_detached", &[root.into()])?;
		self.builder
			.build_conditional_branch(pending.into_int_value(), wait, done)?;
		self.builder.position_at_end(wait);
		self.suspend(None, |_| Ok(()))?;
		self.builder.build_unconditional_branch(check)?;
		self.builder.position_at_end(done);
		Ok(())
	}

	/// Returns from the function being lowered: a value of what it returns
	/// (`raw`); a coroutine stores it in its promise and ends.
	pub(crate) fn return_raw(&mut self, raw: Option<BasicValueEnum<'ctx>>) -> Result<(), Error> {
		match self.frame().task.clone() {
			FrameTask::Coroutine(coroutine) => {
				// with a null error when it can't fail (`promise_type`)
				let raw =
					self.to_promise_raw(&self.builder, raw, coroutine.ret, coroutine.throws)?;
				let result = self.builder.build_struct_gep(
					coroutine.promise_type,
					coroutine.promise,
					1,
					"",
				)?;
				self.builder.build_store(result, raw)?;
				self.builder.build_unconditional_branch(coroutine.finish)?;
			}
			FrameTask::Blocking { counted: true } => {
				self.add_blocking_depth(-1)?;
				self.builder
					.build_return(raw.as_ref().map(|raw| raw as _))?;
			}
			_ => {
				self.builder
					.build_return(raw.as_ref().map(|raw| raw as _))?;
			}
		}
		Ok(())
	}

	/// Whether a call of `function` is a blocking call of an `async`
	/// function that starts tasks without suspending (not awaited nor
	/// started): the caller raises the blocking depth around it, so that
	/// its `start`s run at once.
	pub(crate) fn blocking_starter(&self, node: NodeId, function: &Function<'ctx>) -> bool {
		self.tasks.asynchronous
			&& self.is_async_function(function)
			&& !self.tasks.awaited_plain.contains(&node)
			&& !matches!(self.frame().task, FrameTask::Blocking { .. })
			&& self
				.analysis
				.async_summaries
				.get(&function.declaration)
				.is_some_and(|summary| summary.starts && !summary.suspends)
	}

	/// Adds to the thread's blocking depth.
	pub(crate) fn add_blocking_depth(&self, delta: i64) -> Result<(), Error> {
		let i32 = self.context.i32_type();
		let depth = self.runtime_global("fa_blocking_depth")?;
		let value = self.builder.build_load(i32, depth, "")?.into_int_value();
		let value = self
			.builder
			.build_int_add(value, i32.const_int(delta as u64, true), "")?;
		self.builder.build_store(depth, value)?;
		Ok(())
	}

	// ── functions ─────────────────────────────────────────────────────────

	/// The function `lower_function_body` lowers: the async instance being
	/// lowered, or the function of `key`.
	pub(crate) fn function_to_lower(&self, key: NodeId) -> Function<'ctx> {
		match &self.tasks.lowering {
			Some(instance) if instance.key == key => instance.function.clone(),
			_ => self.functions[&key].clone(),
		}
	}

	/// Whether a function declaration is `async`.
	fn is_async_function(&self, function: &Function<'ctx>) -> bool {
		function
			.info
			.sig
			.is_some_and(|sig| self.types().sig(sig).is_async)
	}

	/// Whether a type is an `async` function type.
	pub(crate) fn is_async_function_type(&self, ty: TypeId) -> bool {
		matches!(self.types().kind(ty), TypeKind::Function(sig) if self.types().sig(sig).is_async)
	}

	/// At the start of a function's body: an async instance becomes a
	/// coroutine; the synchronous instance of an `async` function is a
	/// blocking call (it raises the blocking depth when it may start tasks
	/// in functions that aren't `async`).
	pub(crate) fn begin_function_task(&mut self, function: &Function<'ctx>) -> Result<(), Error> {
		if let Some(instance) = self.tasks.lowering.clone()
			&& instance.function.value == function.value
		{
			let mode = function
				.value
				.get_last_param()
				.expect("a mode")
				.into_int_value();
			return self.begin_coroutine(
				function.ret,
				function.throws,
				mode,
				instance.coop,
				false,
				instance.name,
			);
		}
		if !self.tasks.asynchronous || !self.is_async_function(function) {
			return Ok(());
		}
		let summary = self.analysis.async_summaries.get(&function.declaration);
		// one that starts tasks without suspending is called plain when
		// awaited (its tasks start later, `concurrency.md`), and its blocking
		// callers raise the blocking depth (`blocking_starter`)
		if summary.is_some_and(|summary| summary.starts && !summary.suspends) {
			return Ok(());
		}
		let counted = summary.is_some_and(|summary| summary.starts);
		if counted {
			self.add_blocking_depth(1)?;
		}
		self.frame_mut().task = FrameTask::Blocking { counted };
		Ok(())
	}

	/// After the parameters of an async instance are bound: a detached
	/// task owns them, and a started task waits for its first turn.
	pub(crate) fn initial_suspend(
		&mut self,
		function: &Function<'ctx>,
		read: &[bool],
		unnamed: u32,
	) -> Result<(), Error> {
		let Some(coroutine) = self.coroutine() else {
			return self.unnamed_parameters(function, unnamed, None);
		};
		let (params, by_pointer) = (&function.info.params, &function.by_pointer);
		let owns = self.mode_has(coroutine.mode, MODE_OWNS)?;
		let views = self.mode_has(coroutine.mode, MODE_OWNS | MODE_VIEWS)?;
		let flag = self.alloca(Repr::Bool, "owns_parameters")?;
		self.builder.build_store(flag.pointer, owns)?;
		// the box of a union argument it borrows may be its starter's
		// (`box_widened`), and a variadic array its starter's statement's: a
		// started task reads its own copy of the block
		let boxes: Vec<(Slot<'ctx>, bool)> = params
			.iter()
			.enumerate()
			// A lambda receives its array by value even when writable.
			// Its pointer must still reach the caller's array of views.
			.filter(|(index, param)| {
				!by_pointer[*index]
					&& !self.is_moved_parameter(param.symbol)
					&& (!param.variadic || self.reads_only(function, *index))
			})
			.filter_map(|(_, param)| Some((param, *self.slots.get(&param.symbol)?)))
			.filter(|(param, slot)| holds_block(param.variadic, slot.repr))
			.map(|(param, slot)| (slot, param.default.is_some()))
			.collect();
		if !boxes.is_empty() {
			let started = self.mode_has(coroutine.mode, MODE_STARTED)?;
			for (slot, defaulted) in boxes {
				// a parameter whose default ran owns its value (`receive_arguments`)
				let default_ran = defaulted.then(|| self.default_flag(slot.pointer)).flatten();
				let copy = match default_ran {
					Some(ran) => {
						let ran = self.builder.build_load(self.context.bool_type(), ran, "")?;
						let given = self.builder.build_not(ran.into_int_value(), "")?;
						self.builder.build_and(started, given, "")?
					}
					None => started,
				};
				self.own_block(slot, copy)?;
			}
		}
		for (index, param) in params.iter().enumerate() {
			// a value it changes that isn't a borrowed aggregate (a handle): a
			// detached call's slot, or a thunk's, which dies with its call
			// (`async_value_entry`): the task copies it
			let thunk_slot = self.thunk_slot(function, index);
			if by_pointer.get(index) == Some(&true)
				&& let Some(&source) = self.slots.get(&param.symbol)
				&& (param.variadic || thunk_slot || self.borrows_parameter(source.repr))
			{
				// An awaited/kept task borrows the caller's place. A detached
				// task moves what its call gave it (`given_place`, calls.rs)
				// into a snapshot before its first suspend, and one lent a view
				// copies what it reads; a default that ran is its own already
				// (`receive_arguments`).
				let given = match self.default_flag(source.pointer) {
					Some(ran) => {
						let bool = self.context.bool_type();
						let ran = self.builder.build_load(bool, ran, "")?.into_int_value();
						let given = self.builder.build_not(ran, "")?;
						self.builder.build_and(owns, given, "")?
					}
					None => owns,
				};
				// A thunk's slot dies when it returns. Keep the pointer to
				// the same writable union box or variadic array in the frame.
				let copied = if param.variadic || (thunk_slot && holds_block(false, source.repr)) {
					self.context.bool_type().const_all_ones()
				} else if read[index] || thunk_slot {
					views
				} else {
					given
				};
				let owned = self.alloca(Repr::Bool, "given_parameter")?;
				self.builder.build_store(owned.pointer, given)?;
				let (parameter, snapshot) = self.snapshot_parameter(source, copied)?;
				// an optional function value its starter converted: its own copy
				if read[index] && matches!(source.repr, Repr::Optional(Scalar::Function(_))) {
					self.started_copy(snapshot, MODE_VIEWS)?;
				}
				self.slots.insert(param.symbol, parameter);
				self.own_flagged(snapshot, owned.pointer);
				continue;
			}
			if by_pointer[index] {
				continue;
			}
			if param.default.is_some() {
				// it owns its default's value, and what a detached start gave
				if let Some(&slot) = self.slots.get(&param.symbol)
					&& let Some(flag) = self.default_flag(slot.pointer)
				{
					let bool = self.context.bool_type();
					let ran = self.builder.build_load(bool, flag, "")?.into_int_value();
					let owned = self.builder.build_or(ran, owns, "")?;
					self.builder.build_store(flag, owned)?;
				}
				continue;
			}
			if let Some(&slot) = self.slots.get(&param.symbol)
				&& self.needs_drop(slot.repr)
				// a move-only parameter is owned already (moved in by the caller)
				&& !self.is_moved_parameter(param.symbol)
			{
				// one its starter lent: its copy (never with `MODE_OWNS`)
				if matches!(slot.repr, Repr::Function(_)) {
					self.started_copy(slot, MODE_VIEWS)?;
				}
				self.own_flagged(slot, flag.pointer);
			}
		}
		self.unnamed_parameters(function, unnamed, Some(flag.pointer))?;
		self.lazy_suspend(coroutine.mode, |_| Ok(()))
	}

	/// The parameter at `source`, or when `copied` its bits copied into the
	/// frame (the second slot): what a started task reads.
	fn snapshot_parameter(
		&mut self,
		source: Slot<'ctx>,
		copied: IntValue<'ctx>,
	) -> Result<(Slot<'ctx>, Slot<'ctx>), Error> {
		let snapshot = self.alloca(source.repr, "detached_parameter")?;
		let borrowed = self.builder.get_insert_block().expect("a block");
		let copy = self.append_block("snapshot_parameter");
		let join = self.append_block("parameter_ready");
		self.builder.build_conditional_branch(copied, copy, join)?;
		self.builder.position_at_end(copy);
		let value = self.load(source)?;
		self.builder
			.build_store(snapshot.pointer, value.value.expect("a value"))?;
		let copied = self.builder.get_insert_block().expect("a block");
		self.builder.build_unconditional_branch(join)?;
		self.builder.position_at_end(join);
		let parameter = self.builder.build_phi(self.pointer_type(), "parameter")?;
		parameter.add_incoming(&[(&source.pointer, borrowed), (&snapshot.pointer, copied)]);
		let pointer = parameter.as_basic_value().into_pointer_value();
		Ok((Slot { pointer, ..source }, snapshot))
	}

	/// Unnamed trailing arguments drop first, in reverse order, for
	/// consumed tasks and for values their detached call owns.
	fn unnamed_parameters(
		&self,
		function: &Function<'ctx>,
		index: u32,
		owns: Option<PointerValue<'ctx>>,
	) -> Result<(), Error> {
		let unnamed = function.info.params.len()..function.params.len();
		for (position, index) in unnamed.zip(index..) {
			let repr = function.params[position].0;
			let consumed = self.types().owns_parameter(function.info.ty, position);
			if !self.needs_drop(repr) || (!consumed && owns.is_none()) {
				continue;
			}
			let given = function
				.value
				.get_nth_param(index)
				.expect("an unnamed parameter");
			let slot = self.alloca(repr, "unnamed_parameter")?;
			let raw = if function.by_pointer[position] {
				self.builder
					.build_load(self.llvm_type(repr), given.into_pointer_value(), "")?
			} else {
				given
			};
			self.builder.build_store(slot.pointer, raw)?;
			if consumed {
				self.cleanups.borrow_mut().push(Cleanup::Local(slot));
			} else if let Some(flag) = owns {
				self.own_flagged(slot, flag);
			}
		}
		Ok(())
	}

	fn own_adapter_parameter(&self, slot: Slot<'ctx>, mode: IntValue<'ctx>) -> Result<(), Error> {
		if self.needs_drop(slot.repr) {
			let flag = self.alloca(Repr::Bool, "owns_parameter")?;
			self.builder
				.build_store(flag.pointer, self.mode_has(mode, MODE_OWNS)?)?;
			self.own_flagged(slot, flag.pointer);
		}
		Ok(())
	}

	/// An adapter snapshots a detached argument, or a read-only view
	/// lent to a kept task, just as a function does in `initial_suspend`.
	pub(crate) fn adapter_parameter(
		&mut self,
		source: Slot<'ctx>,
		read: bool,
	) -> Result<Slot<'ctx>, Error> {
		let mode = self.coroutine().expect("an adapter's task").mode;
		let bits = if read {
			MODE_OWNS | MODE_VIEWS
		} else {
			MODE_OWNS
		};
		let (parameter, snapshot) = self.snapshot_parameter(source, self.mode_has(mode, bits)?)?;
		self.own_adapter_parameter(snapshot, mode)?;
		Ok(parameter)
	}

	/// A detached adapter owns the argument. A kept task needs only
	/// the block of a borrowed union box.
	pub(crate) fn adapter_value(
		&mut self,
		value: Val<'ctx>,
		read: bool,
	) -> Result<Val<'ctx>, Error> {
		let mode = self.coroutine().expect("an adapter's task").mode;
		let slot = self.alloca(value.repr, "given_value")?;
		self.builder
			.build_store(slot.pointer, value.value.expect("a value"))?;
		self.own_adapter_parameter(slot, mode)?;
		if read && holds_block(false, value.repr) {
			let started = self.mode_has(mode, MODE_STARTED)?;
			self.own_block(slot, started)?;
		}
		self.load(slot)
	}

	/// A started task reads its own copy of the block of a union's box or a
	/// variadic array at `slot` when `copy` (it may be its starter's:
	/// `box_widened`, a statement's array), freed when it ends.
	pub(crate) fn own_block(
		&mut self,
		slot: Slot<'ctx>,
		copy: IntValue<'ctx>,
	) -> Result<(), Error> {
		let flag = self.alloca(Repr::Bool, "started_task")?;
		self.builder.build_store(flag.pointer, copy)?;
		self.box_block(slot, flag.pointer, true)?;
		let cleanup = Cleanup::BoxBlock(slot, flag.pointer);
		self.cleanups.borrow_mut().push(cleanup);
		Ok(())
	}

	/// Whether `mode` has one of the `bits`.
	fn mode_has(&self, mode: IntValue<'ctx>, bits: u64) -> Result<IntValue<'ctx>, Error> {
		let i32 = self.context.i32_type();
		let set = self
			.builder
			.build_and(mode, i32.const_int(bits, false), "")?;
		Ok((self.builder).build_int_compare(IntPredicate::NE, set, i32.const_zero(), "")?)
	}

	/// The flag of the value a parameter with a default owns at `pointer`
	/// (`Cleanup::Flagged`: set when its default ran, `receive_arguments`).
	fn default_flag(&self, pointer: PointerValue<'ctx>) -> Option<PointerValue<'ctx>> {
		self.cleanups
			.borrow()
			.iter()
			.find_map(|cleanup| match cleanup {
				Cleanup::Flagged(owned, flag) if owned.pointer == pointer => Some(*flag),
				_ => None,
			})
	}

	/// Suspends when `mode` says the task is started (lazy).
	pub(crate) fn lazy_suspend(
		&mut self,
		mode: IntValue<'ctx>,
		on_destroy: impl FnOnce(&mut Self) -> Result<(), Error>,
	) -> Result<(), Error> {
		let lazy = self.mode_has(mode, MODE_LAZY)?;
		let wait = self.append_block("started");
		let run = self.append_block("first_turn");
		self.builder.build_conditional_branch(lazy, wait, run)?;
		self.builder.position_at_end(wait);
		self.suspend(None, on_destroy)?;
		self.builder.build_unconditional_branch(run)?;
		self.builder.position_at_end(run);
		Ok(())
	}

	/// The start of the async entry of an adapter (`lower_next_adapter`): a
	/// coroutine, which awaits its call at `node` of a value of type `from`
	/// when it is `async` (`lower_next_adapter` waits for its first turn).
	pub(crate) fn begin_adapter_task(
		&mut self,
		closure: BasicValueEnum<'ctx>,
		ret: Repr,
		throws: bool,
		from: TypeId,
		node: NodeId,
	) -> Result<BasicValueEnum<'ctx>, Error> {
		let function = self.frame().function;
		let mode = function.get_last_param().expect("a mode").into_int_value();
		let name = format!("a function value given at {}", self.location(node.index()));
		self.begin_coroutine(ret, throws, mode, true, false, name)?;
		if self.is_async_function_type(from) {
			self.tasks.call_modes.insert(node, CallMode::Await);
		}
		let slot = self.alloca(Repr::Function(from), "converted")?;
		self.builder.build_store(slot.pointer, closure)?;
		self.started_copy(slot, MODE_STARTED | MODE_OWNS)?;
		Ok(self
			.builder
			.build_load(self.closure_type(), slot.pointer, "")?)
	}

	/// What a started task (its mode has `bits`) read from its environment,
	/// maybe its starter's temporary, before its first turn (a capture of a
	/// closure owning it, an adapter's value, a function value converted for
	/// it): its own copy, dropped when it ends.
	pub(crate) fn started_copy(&mut self, slot: Slot<'ctx>, bits: u64) -> Result<(), Error> {
		let Some(coroutine) = self.coroutine().filter(|_| self.needs_drop(slot.repr)) else {
			return Ok(());
		};
		let started = self.mode_has(coroutine.mode, bits)?;
		let flag = self.alloca(Repr::Bool, "started_task")?;
		self.builder.build_store(flag.pointer, started)?;
		let copy = self.append_block("copy_environment_value");
		let join = self.append_block("environment_value_ready");
		self.builder.build_conditional_branch(started, copy, join)?;
		self.builder.position_at_end(copy);
		let value = self.emit_copy(self.load(slot)?)?;
		self.builder
			.build_store(slot.pointer, value.value.expect("a value"))?;
		self.builder.build_unconditional_branch(join)?;
		self.builder.position_at_end(join);
		self.own_flagged(slot, flag.pointer);
		Ok(())
	}

	/// At the end of a function's body: the end of a coroutine.
	pub(crate) fn end_function_task(&mut self) -> Result<(), Error> {
		self.end_coroutine()
	}

	/// [`Lowering::async_instance`], for the units of a program compiled
	/// per unit (`units.rs`).
	pub(crate) fn async_instance_of(
		&mut self,
		function: &Function<'ctx>,
	) -> Result<FunctionValue<'ctx>, Error> {
		self.async_instance(function)
	}

	/// The async instance of a function, declared on first use and lowered
	/// later (`lower_next_async_instance`).
	fn async_instance(&mut self, function: &Function<'ctx>) -> Result<FunctionValue<'ctx>, Error> {
		if let Some(instance) = self.tasks.instances.get(&function.value) {
			return Ok(instance.function.value);
		}
		let sync_type = function.value.get_type();
		let mut params: Vec<BasicMetadataTypeEnum<'ctx>> = sync_type.get_param_types();
		params.push(self.context.i32_type().into());
		let ty = self.pointer_type().fn_type(&params, false);
		// a function of another unit (a program compiled per unit): its unit
		// defines its async instance
		if let Some(value) = self.remote_async_instance(function, ty) {
			return Ok(value);
		}
		let Some((file, key)) = self.function_key(function.value) else {
			return Err(Error::Llvm(
				"an async instance of a function that isn't lowered".into(),
			));
		};
		let sync_name = function.value.get_name().to_string_lossy().into_owned();
		let value =
			self.module
				.add_function(&format!("{sync_name}.async"), ty, Some(Linkage::Internal));
		value.set_call_conventions(FAST_CALLING_CONVENTION);
		self.runtime.add_attributes(value, &["nounwind"]);
		self.export_async_instance(&sync_name, value);
		let name = sync_name
			.strip_prefix("fa.")
			.unwrap_or(&sync_name)
			.to_string();
		let instance = AsyncInstance {
			function: Function {
				value,
				..function.clone()
			},
			file,
			key,
			coop: self.is_async_function(function),
			name,
		};
		self.tasks.instances.insert(function.value, instance);
		self.tasks.pending.push(function.value);
		Ok(value)
	}

	/// Lowers the next async instance requested; false when none is left.
	pub(crate) fn lower_next_async_instance(&mut self) -> Result<bool, Error> {
		let Some(sync) = self.tasks.pending.pop() else {
			return Ok(false);
		};
		let instance = self.tasks.instances[&sync].clone();
		let current = self.file;
		self.switch_file(instance.file);
		let key = instance.key;
		let previous = self.tasks.lowering.replace(instance);
		let result = self.lower_function(key);
		self.tasks.lowering = previous;
		self.switch_file(current);
		result?;
		Ok(true)
	}

	/// `fa_resume` and `fa_destroy`, which the runtime calls: what
	/// `llvm.coro.resume` and `llvm.coro.destroy` lower to, a `fastcc` call
	/// of the first or the second pointer of the frame (finished blocks have
	/// a destroy function too, also in synchronous mode).
	pub(crate) fn define_coroutine_shims(&self) -> Result<(), Error> {
		for (name, index) in [("fa_resume", 0), ("fa_destroy", 1)] {
			let Some(function) = self.module.get_function(name) else {
				continue;
			};
			if function.count_basic_blocks() > 0 {
				continue;
			}
			function.set_linkage(Linkage::Internal);
			self.runtime.add_attributes(function, &["nounwind"]);
			let builder = self.context.create_builder();
			builder.position_at_end(self.context.append_basic_block(function, "entry"));
			let frame = function
				.get_nth_param(0)
				.expect("a frame")
				.into_pointer_value();
			self.build_frame_call(&builder, frame, index)?;
			builder.build_return(None)?;
		}
		Ok(())
	}

	/// The drop of a task: `fa_task_drop` (a task not done is cancelled);
	/// in synchronous mode, a finished block's destroy function (no event
	/// loop). Null and 1 (cancelled) are no tasks.
	pub(crate) fn build_task_drop(
		&self,
		builder: &inkwell::builder::Builder<'ctx>,
		frame: PointerValue<'ctx>,
	) -> Result<(), Error> {
		if self.tasks.asynchronous {
			builder.build_call(self.runtime.function("fa_task_drop")?, &[frame.into()], "")?;
			return Ok(());
		}
		let function = builder
			.get_insert_block()
			.and_then(|block| block.get_parent())
			.expect("a function");
		let address = builder.build_ptr_to_int(frame, self.usize, "")?;
		let task = builder.build_int_compare(
			IntPredicate::UGT,
			address,
			self.usize.const_int(1, false),
			"",
		)?;
		let destroy = self.context.append_basic_block(function, "destroy_task");
		let after = self.context.append_basic_block(function, "task_dropped");
		builder.build_conditional_branch(task, destroy, after)?;
		builder.position_at_end(destroy);
		self.build_frame_call(builder, frame, 1)?;
		builder.build_unconditional_branch(after)?;
		builder.position_at_end(after);
		Ok(())
	}

	/// Calls the resume (0) or destroy (1) function of a frame.
	fn build_frame_call(
		&self,
		builder: &inkwell::builder::Builder<'ctx>,
		frame: PointerValue<'ctx>,
		index: u64,
	) -> Result<(), Error> {
		let pointer = self.pointer_type();
		let slot = unsafe {
			builder.build_in_bounds_gep(
				pointer,
				frame,
				&[self.usize.const_int(index, false)],
				"",
			)?
		};
		let target = builder.build_load(pointer, slot, "")?.into_pointer_value();
		let ty = self.context.void_type().fn_type(&[pointer.into()], false);
		let call = builder.build_indirect_call(ty, target, &[frame.into()], "")?;
		call.set_call_convention(FAST_CALLING_CONVENTION);
		Ok(())
	}

	// ── the top level ─────────────────────────────────────────────────────

	/// The top level of an asynchronous program: a coroutine, run by the
	/// event loop from `main` (`fa_run_main`), which then flushes, reports
	/// leaks and exits with the entry function's code.
	pub(crate) fn lower_async_main(&mut self) -> Result<(), Error> {
		self.lower_async_main_of(|this, top| this.lower_top_level(top), |_, _| Ok(()))
	}

	/// [`Lowering::lower_async_main`] with another body for the coroutine
	/// (`body`), and code run by `main` before it (`prepare`): the tests
	/// (`testing.rs`).
	pub(crate) fn lower_async_main_of(
		&mut self,
		body: impl FnOnce(&mut Self, FunctionValue<'ctx>) -> Result<(), Error>,
		prepare: impl FnOnce(&mut Self, FunctionValue<'ctx>) -> Result<(), Error>,
	) -> Result<(), Error> {
		let i32 = self.context.i32_type();
		let top_type = self.pointer_type().fn_type(&[i32.into()], false);
		let top = self
			.module
			.add_function("fa.top_level", top_type, Some(Linkage::Internal));
		top.set_call_conventions(FAST_CALLING_CONVENTION);
		self.runtime.add_attributes(top, &["nounwind"]);
		self.begin_function(top, Repr::Void, None);
		let mode = top.get_nth_param(0).expect("a mode").into_int_value();
		// its loops spend the coop budget too (design/decisions.md, top-level
		// back-edges)
		self.begin_coroutine(Repr::Void, false, mode, true, true, "main".to_string())?;
		body(self, top)?;
		self.end_coroutine()?;
		self.end_function()?;

		let main = self.declare_main();
		self.begin_function(main, Repr::Void, None);
		self.start_program(main)?;
		prepare(self, main)?;
		let call = self
			.builder
			.build_call(top, &[i32.const_zero().into()], "root")?;
		call.set_call_convention(FAST_CALLING_CONVENTION);
		let root = call
			.try_as_basic_value()
			.basic()
			.expect("a frame")
			.into_pointer_value();
		let dev = i32.const_int(u64::from(self.tasks.dev), false);
		if self.target == Target::Wasm {
			return self.wasm_event_loop(root, dev);
		}
		self.call_runtime("fa_run_main", &[root.into(), dev.into()])?;
		self.release_reactivity()?;
		self.runtime.report_entry_error(&self.builder)?;
		self.call_runtime("fa_flush", &[])?;
		if self.leak_check {
			self.call_runtime("fa_leak_check", &[])?;
		}
		if let Some(status) = self.tasks.exit_status {
			let code = self.builder.build_load(i32, status, "")?;
			let exit = self.runtime.exit()?;
			self.builder.build_call(exit, &[code.into()], "")?;
		}
		self.builder.build_return(Some(&i32.const_zero()))?;
		self.end_function()
	}

	/// The end of `_start` on wasm (step W1): the host's event loop drives
	/// the executor. `_start` gives the root to the runtime and returns;
	/// `fa_run` (exported) runs a batch of the event loop, `fa_wake`
	/// (exported) queues the task of a wait the host completed, and
	/// `fa.finish` (the end of `main`: flush, leak check, exit code) runs
	/// once the root and the detached tasks are done.
	fn wasm_event_loop(
		&mut self,
		root: PointerValue<'ctx>,
		dev: IntValue<'ctx>,
	) -> Result<(), Error> {
		let i32 = self.context.i32_type();
		let void = self.context.void_type();
		let start = self.builder.get_insert_block().expect("a block");
		// the end of `main`
		let finish = self.module.add_function(
			"fa.finish",
			void.fn_type(&[], false),
			Some(Linkage::Internal),
		);
		self.runtime.add_attributes(finish, &["nounwind"]);
		let entry = self.context.append_basic_block(finish, "entry");
		self.builder.position_at_end(entry);
		self.release_reactivity()?;
		self.runtime.report_entry_error(&self.builder)?;
		self.call_runtime("fa_flush", &[])?;
		if self.leak_check {
			self.call_runtime("fa_leak_check", &[])?;
		}
		if let Some(status) = self.tasks.exit_status {
			let code = self.builder.build_load(i32, status, "")?;
			let exit = self.runtime.exit()?;
			self.builder.build_call(exit, &[code.into()], "")?;
		}
		self.builder.build_return(None)?;
		// the exports of the loader
		let exported = |name: &str, function: FunctionValue<'ctx>| {
			function.add_attribute(
				inkwell::attributes::AttributeLoc::Function,
				self.context
					.create_string_attribute("wasm-export-name", name),
			);
			self.runtime.add_attributes(function, &["nounwind"]);
		};
		let run =
			self.module
				.add_function("fa_run", i32.fn_type(&[], false), Some(Linkage::External));
		exported("fa_run", run);
		let entry = self.context.append_basic_block(run, "entry");
		self.builder.position_at_end(entry);
		let batch = self.runtime.function("fa_wasm_run")?;
		let status = self
			.builder
			.build_call(batch, &[], "")?
			.try_as_basic_value()
			.basic()
			.expect("a status");
		self.builder.build_return(Some(&status))?;
		let pointer = self.pointer_type();
		let wake = self.module.add_function(
			"fa_wake",
			void.fn_type(&[pointer.into()], false),
			Some(Linkage::External),
		);
		exported("fa_wake", wake);
		let entry = self.context.append_basic_block(wake, "entry");
		self.builder.position_at_end(entry);
		let token = wake.get_nth_param(0).expect("a token");
		self.call_runtime("fa_wasm_wake", &[token.into()])?;
		self.builder.build_return(None)?;
		// `_start`
		self.builder.position_at_end(start);
		let finish = finish.as_global_value().as_pointer_value();
		self.call_runtime("fa_wasm_start", &[root.into(), dev.into(), finish.into()])?;
		self.builder.build_return(None)?;
		self.end_function()
	}

	/// At the end of the top level's coroutine: the exit code of the entry
	/// function, for `main`.
	pub(crate) fn store_exit_status(&mut self) -> Result<(), Error> {
		let Some(code) = self.exit_code else {
			return Ok(());
		};
		let i32 = self.context.i32_type();
		let status = match self.tasks.exit_status {
			Some(status) => status,
			None => {
				let global = self.module.add_global(i32, None, "fa.exit_status");
				global.set_linkage(Linkage::Internal);
				global.set_initializer(&i32.const_zero());
				let pointer = global.as_pointer_value();
				self.tasks.exit_status = Some(pointer);
				pointer
			}
		};
		let value = self.builder.build_load(i32, code, "")?;
		self.builder.build_store(status, value)?;
		Ok(())
	}

	/// The call of the entry function: awaited by the top level of an
	/// asynchronous program when it may suspend.
	pub(crate) fn entry_call(
		&mut self,
		function: &Function<'ctx>,
		arguments: &[BasicMetadataValueEnum<'ctx>],
	) -> Result<Option<BasicValueEnum<'ctx>>, Error> {
		let suspends = self
			.analysis
			.async_summaries
			.get(&function.declaration)
			.is_some_and(|summary| summary.suspends);
		if !(self.in_coroutine() && suspends) {
			let call = self.builder.build_call(function.value, arguments, "")?;
			call.set_call_convention(FAST_CALLING_CONVENTION);
			return Ok(call.try_as_basic_value().basic());
		}
		let instance = self.async_instance(function)?;
		let frame = self.call_async(instance, arguments, 0)?;
		self.await_frame(frame, None, false, &[])?;
		self.take_result(frame, function.ret, function.throws)
	}

	// ── tasks ─────────────────────────────────────────────────────────────

	/// Calls an async instance with a mode: its frame.
	fn call_async(
		&self,
		instance: FunctionValue<'ctx>,
		arguments: &[BasicMetadataValueEnum<'ctx>],
		mode: u64,
	) -> Result<PointerValue<'ctx>, Error> {
		let mut arguments = arguments.to_vec();
		arguments.push(self.context.i32_type().const_int(mode, false).into());
		let call = self.builder.build_call(instance, &arguments, "task")?;
		call.set_call_convention(FAST_CALLING_CONVENTION);
		Ok(call
			.try_as_basic_value()
			.basic()
			.expect("a frame")
			.into_pointer_value())
	}

	/// Whether a frame is done (`llvm.coro.done`: its resume pointer is null).
	fn frame_done(&self, frame: PointerValue<'ctx>) -> Result<IntValue<'ctx>, Error> {
		let resume = self
			.builder
			.build_load(self.pointer_type(), frame, "resume")?
			.into_pointer_value();
		Ok(self.builder.build_is_null(resume, "done")?)
	}

	/// Waits until a task is done, in the coroutine being lowered: at once
	/// when it is, else at a suspension point whose destroy edge drops it.
	/// The `await` of a task (`checked`) suspends when the running task was
	/// dropped, even if the task is done: `turn` destroys it (as on JavaScript).
	fn await_frame(
		&mut self,
		frame: PointerValue<'ctx>,
		node: Option<NodeId>,
		checked: bool,
		write_backs: &[WriteBack<'ctx>],
	) -> Result<(), Error> {
		let coroutine = self.coroutine().expect("a coroutine");
		let mut done = self.frame_done(frame)?;
		if checked {
			let dropped = self.runtime.function("fa_task_dropped")?;
			let dropped = self.call_value(dropped, &[])?.into_int_value();
			done = self
				.builder
				.build_and(done, self.builder.build_not(dropped, "")?, "")?;
		}
		let wait = self.append_block("await");
		let ready = self.append_block("awaited");
		self.builder.build_conditional_branch(done, ready, wait)?;
		self.builder.position_at_end(wait);
		self.call_runtime("fa_task_await", &[frame.into(), coroutine.handle.into()])?;
		self.suspend(node, |this| {
			this.call_runtime("fa_task_drop", &[frame.into()])?;
			// Cancellation leaves the call at its wait. Write back after the
			// callee's own children and adapters have finished their cleanups.
			let mark = this.mark();
			this.write_backs(write_backs, None, false)?;
			this.end_scope(mark, None)
		})?;
		self.builder.build_unconditional_branch(ready)?;
		self.builder.position_at_end(ready);
		Ok(())
	}

	/// Takes the result out of a done task (as its function returns it),
	/// then frees the task.
	fn take_result(
		&mut self,
		frame: PointerValue<'ctx>,
		ret: Repr,
		throws: bool,
	) -> Result<Option<BasicValueEnum<'ctx>>, Error> {
		let promise = self.promise_of(frame)?;
		let raw = self.load_promise_raw(promise, ret, throws)?;
		self.clear_result_flag(promise)?;
		self.build_frame_call(&self.builder, frame, 1)?;
		Ok(raw)
	}

	/// Marks the result of a task taken (its drop leaves it).
	fn clear_result_flag(&self, promise: PointerValue<'ctx>) -> Result<(), Error> {
		let i32 = self.context.i32_type();
		let flags = self
			.builder
			.build_struct_gep(self.task_header_type(), promise, 4, "")?;
		let value = self.builder.build_load(i32, flags, "")?.into_int_value();
		let value =
			self.builder
				.build_and(value, i32.const_int(!FLAG_RESULT & 0xFFFF_FFFF, false), "")?;
		self.builder.build_store(flags, value)?;
		Ok(())
	}

	/// The value of a raw result: its error raised, its value owned by the
	/// statement.
	fn raw_to_value(
		&mut self,
		raw: Option<BasicValueEnum<'ctx>>,
		ret: Repr,
		throws: bool,
	) -> Result<Val<'ctx>, Error> {
		let value = if throws {
			let Some(raw) = raw else {
				return Ok(Val::void());
			};
			let (value, error) = if ret.has_value() {
				let pair = raw.into_struct_value();
				(
					Some(self.builder.build_extract_value(pair, 0, "")?),
					self.builder
						.build_extract_value(pair, 1, "")?
						.into_pointer_value(),
				)
			} else {
				(None, raw.into_pointer_value())
			};
			self.raise_if_error(error)?;
			value
		} else {
			raw
		};
		Ok(match value {
			Some(value) if ret.has_value() => self.fresh(Val::new(ret, value)),
			_ => Val::void(),
		})
	}

	/// A raw result made of a value (`throws`: and no error).
	fn raw_of_value(
		&self,
		value: Val<'ctx>,
		ret: Repr,
		throws: bool,
	) -> Result<Option<BasicValueEnum<'ctx>>, Error> {
		let Some(raw_type) = self.raw_type(ret, throws) else {
			return Ok(None);
		};
		if !throws {
			return Ok(value.value.or_else(|| Some(super::zero_of(raw_type))));
		}
		if !ret.has_value() {
			return Ok(Some(self.pointer_type().const_null().into()));
		}
		let pair = raw_type.into_struct_type();
		let inner = value
			.value
			.unwrap_or_else(|| super::zero_of(self.llvm_type(ret)));
		let pair = self
			.builder
			.build_insert_value(pair.get_undef(), inner, 0, "")?;
		let pair =
			self.builder
				.build_insert_value(pair, self.pointer_type().const_null(), 1, "")?;
		Ok(Some(pair.as_basic_value_enum()))
	}

	/// A raw result made of an error.
	fn raw_of_error(
		&self,
		error: PointerValue<'ctx>,
		ret: Repr,
	) -> Result<BasicValueEnum<'ctx>, Error> {
		if !ret.has_value() {
			return Ok(error.into());
		}
		let pair = self.raw_type(ret, true).expect("a pair").into_struct_type();
		let pair = self.builder.build_insert_value(
			pair.get_undef(),
			super::zero_of(self.llvm_type(ret)),
			0,
			"",
		)?;
		let pair = self.builder.build_insert_value(pair, error, 1, "")?;
		Ok(pair.as_basic_value_enum())
	}

	/// A finished block holding a raw result: a task done from the start
	/// (a task of a blocking call, A13), with the layout of a frame.
	fn finished_block(
		&mut self,
		raw: Option<BasicValueEnum<'ctx>>,
		ret: Repr,
		throws: bool,
	) -> Result<PointerValue<'ctx>, Error> {
		let promise_type = self.promise_type(ret, throws);
		let size = self.finished_size(promise_type);
		let block = self.allocate(size)?;
		let destroy = self.finished_destroy(ret, throws)?;
		let pointer = self.pointer_type();
		self.builder.build_store(block, pointer.const_null())?;
		let destroy_slot = unsafe {
			self.builder.build_in_bounds_gep(
				pointer,
				block,
				&[self.usize.const_int(1, false)],
				"",
			)?
		};
		self.builder
			.build_store(destroy_slot, destroy.as_global_value().as_pointer_value())?;
		let promise = self.promise_of(block)?;
		let i32 = self.context.i32_type();
		let header = self.task_header_type().const_named_struct(&[
			pointer.const_null().into(),
			pointer.const_null().into(),
			pointer.const_null().into(),
			i32.const_int(STATE_DONE, false).into(),
			i32.const_int(FLAG_RESULT, false).into(),
			pointer.array_type(4).const_zero().into(),
		]);
		let header_pointer = self
			.builder
			.build_struct_gep(promise_type, promise, 0, "")?;
		self.builder.build_store(header_pointer, header)?;
		let raw = self.to_promise_raw(&self.builder, raw, ret, throws)?;
		let result = self
			.builder
			.build_struct_gep(promise_type, promise, 1, "")?;
		self.builder.build_store(result, raw)?;
		Ok(block)
	}

	/// The size of a finished block: the two pointers of a frame's header,
	/// padded to 16 bytes, then the promise.
	fn finished_size(&self, promise_type: StructType<'ctx>) -> IntValue<'ctx> {
		let size = promise_type.size_of().expect("a sized promise");
		let size = self
			.builder
			.build_int_cast(size, self.usize, "")
			.expect("a size");
		self.builder
			.build_int_add(size, self.usize.const_int(TASK_AT, false), "")
			.expect("a size")
	}

	/// The destroy function of the finished blocks of a result shape
	/// (called by `llvm.coro.destroy`, so `fastcc`): drops the result when
	/// it wasn't taken, then frees the block.
	fn finished_destroy(&mut self, ret: Repr, throws: bool) -> Result<FunctionValue<'ctx>, Error> {
		let key = format!("{ret:?}.{throws}.{:?}", self.bindings.borrow().len());
		if let Some(function) = self.tasks.finished.get(&key) {
			return Ok(*function);
		}
		let pointer = self.pointer_type();
		let function = self.module.add_function(
			"fa.finished_task.destroy",
			self.context.void_type().fn_type(&[pointer.into()], false),
			Some(Linkage::Internal),
		);
		function.set_call_conventions(FAST_CALLING_CONVENTION);
		self.runtime.add_attributes(function, &["nounwind"]);
		self.tasks.finished.insert(key, function);
		let resume = self.builder.get_insert_block().expect("a block");
		let outer = self.frame.take();
		self.begin_function(
			function,
			Repr::Void,
			outer.as_ref().and_then(|frame| frame.owner),
		);
		let result = (|| -> Result<(), Error> {
			let block = function
				.get_nth_param(0)
				.expect("a block")
				.into_pointer_value();
			let promise_type = self.promise_type(ret, throws);
			let promise = self.promise_of(block)?;
			if self.raw_type(ret, throws).is_some() && (self.needs_drop(ret) || throws) {
				let header = self
					.builder
					.build_struct_gep(promise_type, promise, 0, "")?;
				self.drop_promise_result(header, promise, promise_type, ret, throws)?;
			}
			let size = self.finished_size(promise_type);
			let align = self.usize.const_int(u64::from(PROMISE_ALIGN), false);
			self.builder.build_call(
				self.runtime.free()?,
				&[block.into(), size.into(), align.into()],
				"",
			)?;
			self.builder.build_return(None)?;
			Ok(())
		})();
		let ended = self.end_function();
		self.frame = outer;
		self.builder.position_at_end(resume);
		result?;
		ended?;
		Ok(function)
	}

	/// How `start` runs here: `Some(true)` lazily (a task queued), `Some(false)`
	/// at once (a finished block), `None` as the blocking depth says.
	fn start_kind(&self) -> Option<bool> {
		if !self.tasks.asynchronous {
			return Some(false);
		}
		match self.frame().task {
			FrameTask::Coroutine(_) => Some(true),
			FrameTask::Blocking { .. } => Some(false),
			FrameTask::Plain => None,
		}
	}

	fn blocking_depth_is_positive(&self) -> Result<IntValue<'ctx>, Error> {
		let i32 = self.context.i32_type();
		let depth = self.runtime_global("fa_blocking_depth")?;
		let depth = self.builder.build_load(i32, depth, "")?.into_int_value();
		Ok(self
			.builder
			.build_int_compare(IntPredicate::SGT, depth, i32.const_zero(), "")?)
	}

	/// Branches on the blocking depth: `eager` builds the task of a
	/// blocking call, `lazy` a queued one; the task they give, or nothing.
	fn by_blocking_depth(
		&mut self,
		eager: impl FnOnce(&mut Self) -> Result<Option<PointerValue<'ctx>>, Error>,
		lazy: impl FnOnce(&mut Self) -> Result<Option<PointerValue<'ctx>>, Error>,
	) -> Result<Option<PointerValue<'ctx>>, Error> {
		let blocking = self.blocking_depth_is_positive()?;
		let eager_block = self.append_block("start_blocking");
		let lazy_block = self.append_block("start_task");
		let join = self.append_block("started");
		self.builder
			.build_conditional_branch(blocking, eager_block, lazy_block)?;
		self.builder.position_at_end(eager_block);
		let first = eager(self)?;
		let first_end = self.builder.get_insert_block().expect("a block");
		self.builder.build_unconditional_branch(join)?;
		self.builder.position_at_end(lazy_block);
		let second = lazy(self)?;
		let second_end = self.builder.get_insert_block().expect("a block");
		self.builder.build_unconditional_branch(join)?;
		self.builder.position_at_end(join);
		Ok(match (first, second) {
			(Some(first), Some(second)) => {
				let phi = self.builder.build_phi(self.pointer_type(), "task")?;
				phi.add_incoming(&[(&first, first_end), (&second, second_end)]);
				Some(phi.as_basic_value().into_pointer_value())
			}
			_ => None,
		})
	}

	/// A nested projected box has no slot in a task's view record.
	pub(super) fn task_borrows_view(&self, node: NodeId) -> bool {
		if !self.tasks.asynchronous {
			return false;
		}
		let parents = self.parents();
		let mut outer = parents[node.index()];
		if let Some(fa_parser::Node::Assignment { .. }) = self.tree.nodes.get(outer) {
			outer = parents[outer];
		}
		let escapes = |call| {
			let result = match self.signature(self.type_of(call)) {
				Some(signature) => signature.ret,
				None if self.analysis.call(call).is_some() => self.type_of(call),
				None => TypeId::NEVER,
			};
			self.tasks.call_modes.contains_key(&call)
				|| self.types().may_carry_task(self.concrete_type(result))
		};
		escapes(node) || outer != usize::MAX && escapes(NodeId::new(outer))
	}

	/// Whether the call `node` is started (its task may outlive the frame).
	pub(crate) fn is_started_call(&self, node: NodeId) -> bool {
		self.started_task(node).is_some()
	}

	pub(super) fn started_task(&self, node: NodeId) -> Option<TypeId> {
		match self.tasks.call_modes.get(&node) {
			Some(CallMode::Start { task, .. }) => Some(*task),
			_ => None,
		}
	}

	/// The task-bearing fields, in physical layout order.
	fn task_fields(&self, repr: Repr) -> Vec<(u32, TypeId)> {
		let fields = match repr {
			Repr::Object(ty) => self
				.types()
				.fields_of(ty)
				.iter()
				.map(|field| field.ty)
				.collect(),
			Repr::Tuple(ty) => self.tuple_items(ty),
			_ => unreachable!("an aggregate"),
		};
		fields
			.into_iter()
			.map(|ty| self.concrete_type(ty))
			.enumerate()
			.filter(|&(_, ty)| self.types().may_carry_task(ty))
			.map(|(i, ty)| (i as u32, ty))
			.collect()
	}

	/// Keep the one-task path allocation-free at run time, including through
	/// optionals and fields. A dynamic result follows its own continuations.
	pub(super) fn view_task(
		&self,
		ty: TypeId,
		at: NodeId,
	) -> Result<(TaskProjection, TypeId), Error> {
		let repr = self.repr_of(self.concrete_type(ty), at.index())?;
		let mut current = repr;
		let mut fields = Vec::new();
		loop {
			match current {
				Repr::Task(task) => {
					let TypeKind::Task(inner, _) = self.types().kind(task) else {
						unreachable!()
					};
					return Ok((
						TaskProjection {
							repr,
							path: TaskPath::One(fields),
						},
						inner,
					));
				}
				Repr::Optional(scalar) => {
					fields.push(None);
					current = scalar.repr();
				}
				Repr::Object(_) | Repr::Tuple(_) => {
					let candidates = self.task_fields(current);
					let &[(index, ty)] = candidates.as_slice() else {
						break;
					};
					fields.push(Some(index));
					current = self.repr_of(ty, at.index())?;
				}
				_ => break,
			}
		}
		Ok((
			TaskProjection {
				repr,
				path: TaskPath::Many(at),
			},
			TypeId::NEVER,
		))
	}

	/// Storage shared with a started or returned task. The first three
	/// pointers are the runtime's FaWriteBack. The place outlives the task
	/// by the analyzer's borrow rule. The view and any new union box do not
	/// own their contents, so only this one allocation needs freeing.
	pub(super) fn task_view(
		&mut self,
		place: Slot<'ctx>,
		repr: Repr,
		member: &ViewMember,
		changed: bool,
		boxed: bool,
		children: &[TaskProjection],
	) -> Result<(PointerValue<'ctx>, Slot<'ctx>, PointerValue<'ctx>), Error> {
		let header = self.pointer_type().array_type(3);
		let payload = if boxed {
			self.box_type(Some(member.repr))
		} else if let Some(largest) = member
			.projections
			.iter()
			.map(|&(_, ty)| self.box_type(Some(Repr::Object(ty))))
			.max_by_key(|ty| self.target_data().get_abi_size(ty))
		{
			largest
		} else {
			self.context.struct_type(&[], false)
		};
		let layout = self.context.struct_type(
			&[
				header.into(),
				self.pointer_type().into(),
				self.llvm_type(repr),
				payload.into(),
			],
			false,
		);
		let record = self.task_view_record(layout, children, |this, record| {
			if changed {
				let destination = this.builder.build_struct_gep(layout, record, 1, "")?;
				let destination = if place.repr.boxed_union() {
					destination
				} else {
					this.builder
						.build_load(this.pointer_type(), destination, "")?
						.into_pointer_value()
				};
				this.write_back(&WriteBack::Fields {
					place: Slot {
						pointer: destination,
						repr: place.repr,
					},
					view: Slot {
						pointer: this.builder.build_struct_gep(layout, record, 2, "")?,
						repr,
					},
					member: member.clone(),
				})?;
			}
			Ok(())
		})?;
		let field = |index| self.builder.build_struct_gep(layout, record, index, "");
		// The adapter's slot can disappear before a returned task finishes.
		// A union cannot change tags, so save its box directly.
		let destination = if place.repr.boxed_union() {
			self.load(place)?.value.expect("a box").into_pointer_value()
		} else {
			place.pointer
		};
		self.builder.build_store(field(1)?, destination)?;
		let view = Slot {
			pointer: field(2)?,
			repr,
		};
		Ok((record, view, field(3)?))
	}

	/// A computed argument has no place to lend. Keep it in the task
	/// record, owned by the caller until all later arguments succeed.
	pub(super) fn task_argument(
		&mut self,
		value: Val<'ctx>,
		mut tasks: Vec<TaskProjection>,
		at: NodeId,
	) -> Result<(PointerValue<'ctx>, Option<WriteBack<'ctx>>), Error> {
		let repr = value.repr;
		let layout = self.context.struct_type(
			&[
				self.pointer_type().array_type(3).into(),
				self.llvm_type(repr),
			],
			false,
		);
		let record = self.task_view_record(layout, &tasks[1..], |this, record| {
			let pointer = this.builder.build_struct_gep(layout, record, 1, "")?;
			this.drop_at(&this.builder, repr, pointer)
		})?;
		let pointer = self.builder.build_struct_gep(layout, record, 1, "")?;
		let slot = Slot { pointer, repr };
		self.store(slot, value, at)?;
		self.cleanups.borrow_mut().push(Cleanup::Local(slot));
		Ok((
			pointer,
			Some(WriteBack::TaskView {
				record,
				task: tasks.remove(0),
				owner: Some(slot),
				publish: None,
			}),
		))
	}

	/// Addresses retained by a variadic call until its last borrower ends.
	pub(super) fn task_pointers(
		&mut self,
		addresses: &[PointerValue<'ctx>],
		mut tasks: Vec<TaskProjection>,
		finish: impl Fn(&mut Self, &[PointerValue<'ctx>]) -> Result<(), Error>,
	) -> Result<WriteBack<'ctx>, Error> {
		let pointer = self.pointer_type();
		let mut fields = vec![pointer.into(); addresses.len() + 1];
		fields[0] = pointer.array_type(3).into();
		let layout = self.context.struct_type(&fields, false);
		let record = self.task_view_record(layout, &tasks[1..], |this, record| {
			let mut saved = Vec::with_capacity(addresses.len());
			for index in 1..layout.count_fields() {
				let at = this.builder.build_struct_gep(layout, record, index, "")?;
				saved.push(
					this.builder
						.build_load(pointer, at, "")?
						.into_pointer_value(),
				);
			}
			finish(this, &saved)
		})?;
		for (index, address) in addresses.iter().enumerate() {
			let at = self
				.builder
				.build_struct_gep(layout, record, index as u32 + 1, "")?;
			self.builder.build_store(at, *address)?;
		}
		Ok(WriteBack::TaskView {
			record,
			task: tasks.remove(0),
			owner: None,
			publish: None,
		})
	}

	/// Common header, transfer and lifetime for a task's writable storage.
	fn task_view_record(
		&mut self,
		layout: StructType<'ctx>,
		children: &[TaskProjection],
		finish: impl Fn(&mut Self, PointerValue<'ctx>) -> Result<(), Error>,
	) -> Result<PointerValue<'ctx>, Error> {
		let commit = self.task_view_commit(layout, children, &finish)?;
		let size = self
			.usize
			.const_int(self.target_data().get_abi_size(&layout), false);
		let record = self.allocate(size)?;
		self.cleanups
			.borrow_mut()
			.push(Cleanup::TaskView(record, size));
		self.builder.build_store(record, commit)?;
		Ok(record)
	}

	/// A task returning another borrowing task hands it the same record.
	/// An error or cancellation ends the chain and commits partial changes.
	fn task_view_commit(
		&mut self,
		layout: StructType<'ctx>,
		children: &[TaskProjection],
		finish: &impl Fn(&mut Self, PointerValue<'ctx>) -> Result<(), Error>,
	) -> Result<PointerValue<'ctx>, Error> {
		let pointer = self.pointer_type();
		let ty = self
			.context
			.void_type()
			.fn_type(&[pointer.into(), pointer.into()], false);
		let function = self
			.module
			.add_function("fa.write_back", ty, Some(Linkage::Internal));
		self.nested_function(function, Repr::Void, |this| {
			let record = function
				.get_nth_param(0)
				.expect("a record")
				.into_pointer_value();
			if let Some((child, rest)) = children.split_first() {
				let next = this.task_view_commit(layout, rest, finish)?;
				let frame = function
					.get_nth_param(1)
					.expect("a task")
					.into_pointer_value();
				let completed = this.builder.build_is_not_null(frame, "")?;
				let returned = this.append_block("returned");
				let cancelled = this.append_block("cancelled");
				this.builder
					.build_conditional_branch(completed, returned, cancelled)?;
				this.builder.position_at_end(returned);
				let raw = this.load_promise_raw(this.promise_of(frame)?, child.repr, true)?;
				this.builder.build_store(record, next)?;
				this.attach_task_view(record, child, raw, true)?;
				this.builder.build_return(None)?;
				this.builder.position_at_end(cancelled);
			}
			finish(this, record)?;
			let size = this
				.usize
				.const_int(this.target_data().get_abi_size(&layout), false);
			this.drop_entry(Cleanup::TaskView(record, size))?;
			this.builder.build_return(None)?;
			Ok(())
		})?;
		Ok(function.as_global_value().as_pointer_value())
	}

	/// Once all arguments are evaluated the call takes the records, even
	/// on its error or cancellation edge.
	pub(super) fn lend_task_views(&self, write_backs: &[WriteBack<'ctx>]) {
		for write_back in write_backs {
			if let WriteBack::TaskView { record, owner, .. } = write_back {
				if let Some(slot) = owner {
					self.forget_local(*slot);
				}
				self.cleanups.borrow_mut().retain(
					|entry| !matches!(entry, Cleanup::TaskView(pointer, _) if pointer == record),
				);
			}
		}
	}

	pub(super) fn attach_task_view(
		&mut self,
		record: PointerValue<'ctx>,
		task: &TaskProjection,
		raw: Option<BasicValueEnum<'ctx>>,
		throws: bool,
	) -> Result<(), Error> {
		let null = self.pointer_type().const_null();
		let mut frame = null;
		if let Some(mut value) = raw {
			let builder = &self.builder;
			let mut ok = self.context.bool_type().const_all_ones();
			if throws {
				let pair = value.into_struct_value();
				let error = builder
					.build_extract_value(pair, 1, "")?
					.into_pointer_value();
				ok = builder.build_is_null(error, "")?;
				value = builder.build_extract_value(pair, 0, "")?;
			}
			let fields = match &task.path {
				TaskPath::One(fields) => fields,
				TaskPath::Many(at) => {
					self.call_runtime("fa_task_view_begin", &[record.into()])?;
					let mut borrowers = Borrowers {
						at: *at,
						visitors: FxHashMap::default(),
					};
					self.share_view_if(ok, record, Val::new(task.repr, value), &mut borrowers)?;
					return self.call_runtime("fa_task_view_end", &[record.into()]);
				}
			};
			for &field in fields {
				let object = value.into_struct_value();
				if field.is_none() {
					let present = builder.build_extract_value(object, 0, "")?.into_int_value();
					ok = builder.build_select(ok, present, ok, "")?.into_int_value();
				}
				value = builder.build_extract_value(object, field.unwrap_or(1), "")?;
			}
			frame = builder
				.build_select(ok, value.into_pointer_value(), null, "")?
				.into_pointer_value();
		}
		self.call_runtime("fa_task_write_back", &[frame.into(), record.into()])
	}

	/// Never inspect the payload of an absent optional or failed promise.
	fn share_view_if(
		&mut self,
		present: IntValue<'ctx>,
		record: PointerValue<'ctx>,
		value: Val<'ctx>,
		borrowers: &mut Borrowers<'ctx>,
	) -> Result<(), Error> {
		let found = self.append_block("borrowers");
		let done = self.append_block("registered");
		self.builder
			.build_conditional_branch(present, found, done)?;
		self.builder.position_at_end(found);
		self.share_view(record, value, borrowers)?;
		self.builder.build_unconditional_branch(done)?;
		self.builder.position_at_end(done);
		Ok(())
	}

	/// A container is traversed immediately. A task passes the view to
	/// its own result when it succeeds, before giving up its reference.
	fn share_view(
		&mut self,
		record: PointerValue<'ctx>,
		value: Val<'ctx>,
		borrowers: &mut Borrowers<'ctx>,
	) -> Result<(), Error> {
		let repr = value.repr;
		let raw = value.value.expect("a result with tasks");
		let pointer = self.pointer_type();
		let follow = if let Repr::Task(task) = repr {
			let (result, ret, _) = self.task_layout(task, borrowers.at)?;
			if !self.types().may_carry_task(self.concrete_type(result)) {
				return self.call_runtime(
					"fa_task_view_add",
					&[raw.into(), record.into(), pointer.const_null().into()],
				);
			}
			Some(ret)
		} else {
			None
		};
		// In particular, wasm must not turn an inline array's capacity
		// into a parameter per element.
		let argument = self.helper_argument(&self.builder, raw)?;
		let visitor = if let Some(&visitor) = borrowers.visitors.get(&repr) {
			visitor
		} else {
			let ty = self
				.context
				.void_type()
				.fn_type(&[pointer.into(), argument.get_type().into()], false);
			let visitor = self
				.module
				.add_function("fa.share_view", ty, Some(Linkage::Internal));
			self.keep_aggregate_helper(visitor, repr);
			borrowers.visitors.insert(repr, visitor);
			self.nested_function(visitor, Repr::Void, |this| {
				let owner = visitor
					.get_nth_param(0)
					.expect("a record")
					.into_pointer_value();
				let raw = visitor.get_nth_param(1).expect("a container or frame");
				if let Some(ret) = follow {
					let promise = this.promise_of(raw.into_pointer_value())?;
					let pair = this
						.load_promise_raw(promise, ret, true)?
						.expect("a result")
						.into_struct_value();
					let error = this
						.builder
						.build_extract_value(pair, 1, "")?
						.into_pointer_value();
					let ok = this.builder.build_is_null(error, "")?;
					let result = this.builder.build_extract_value(pair, 0, "")?;
					this.share_view_if(ok, owner, Val::new(ret, result), borrowers)?;
				} else {
					let raw = this.helper_parameter(&this.builder, repr, raw)?;
					this.share_view_contents(owner, Val::new(repr, raw), borrowers)?;
				}
				this.builder.build_return(None)?;
				Ok(())
			})?;
			visitor
		};
		if follow.is_some() {
			let callback = visitor.as_global_value().as_pointer_value();
			self.call_runtime(
				"fa_task_view_add",
				&[raw.into(), record.into(), callback.into()],
			)
		} else {
			self.builder
				.build_call(visitor, &[record.into(), argument.into()], "")?;
			Ok(())
		}
	}

	/// Register the frames themselves. Moving or consuming their container
	/// must not change which tasks keep this view alive.
	fn share_view_contents(
		&mut self,
		record: PointerValue<'ctx>,
		value: Val<'ctx>,
		borrowers: &mut Borrowers<'ctx>,
	) -> Result<(), Error> {
		let at = borrowers.at;
		let raw = value.value.expect("a container");
		match value.repr {
			Repr::Optional(_) => {
				let (present, inner) = self.split_optional(&self.builder, value)?;
				self.share_view_if(present, record, inner, borrowers)
			}
			Repr::Tuple(ty) if self.inline_info(ty).is_some() => {
				let array = self.inline_view(value, ty)?;
				self.share_view(record, array, borrowers)
			}
			Repr::Object(_) | Repr::Tuple(_) => {
				let fields = self.task_fields(value.repr);
				if fields.is_empty() {
					return Err(
						self.unsupported(at.index(), "borrowing a view through this task result")
					);
				}
				for (index, ty) in fields {
					let field =
						self.builder
							.build_extract_value(raw.into_struct_value(), index, "")?;
					self.share_view(
						record,
						Val::new(self.repr_of(ty, at.index())?, field),
						borrowers,
					)?;
				}
				Ok(())
			}
			Repr::Array(ty) | Repr::Growing(ty) => {
				let array = raw.into_pointer_value();
				let item = self.item_repr(ty, at)?;
				if matches!(value.repr, Repr::Growing(_)) {
					let length = self.growing_length(&self.builder, array)?;
					return self.for_each_index(length, |this, index| {
						let pointer = this.growing_at(&this.builder, array, item, index)?;
						this.share_view(
							record,
							this.load(Slot {
								pointer,
								repr: item,
							})?,
							borrowers,
						)
					});
				}
				self.for_each_item_value(array, item, self.array_parts(array)?.1, |this, item| {
					this.share_view(record, item, borrowers)
				})
			}
			Repr::Map(_) | Repr::Set(_) => {
				let table = self.table_of(value.repr)?;
				self.for_each_entry(raw.into_pointer_value(), table, |this, entry, _| {
					let item = this.entry_slot(entry, table, table.value.is_some())?;
					this.share_view(record, this.load(item)?, borrowers)
				})
			}
			Repr::Pool(_) | Repr::Columnar(_) => {
				let repr = self.pool_place(value.repr, at)?;
				self.pool_each(raw.into_pointer_value(), |this, pointer, _| {
					this.share_view(record, this.load(Slot { pointer, repr })?, borrowers)
				})
			}
			_ => Err(self.unsupported(at.index(), "borrowing a view through this task result")),
		}
	}

	/// A function value (or its optional) converted for the call `call`,
	/// started and kept: an adapter, a temporary of its statement the analyzer
	/// doesn't see, which the task copies (`MODE_VIEWS`, `initial_suspend`).
	pub(crate) fn lend_converted(&mut self, call: NodeId, value: Val<'ctx>) {
		if matches!(
			value.repr,
			Repr::Function(_) | Repr::Optional(Scalar::Function(_))
		) && self.is_started_call(call)
			&& !self.is_detached_start(call)
			&& self.is_temporary(value)
		{
			self.tasks.views.insert(call);
		}
	}

	/// The mode of a call started lazily: `MODE_VIEWS` when it lent a view.
	fn started_mode(&mut self, node: NodeId, detached: bool) -> u64 {
		if detached {
			return MODE_LAZY | MODE_OWNS;
		}
		MODE_LAZY | MODE_STARTED | (MODE_VIEWS * u64::from(self.tasks.views.remove(&node)))
	}

	fn spawn_task(&self, frame: PointerValue<'ctx>, detached: bool) -> Result<(), Error> {
		let detached = self
			.context
			.i32_type()
			.const_int(u64::from(detached), false);
		self.call_runtime("fa_task_spawn", &[frame.into(), detached.into()])?;
		Ok(())
	}

	// Run at once, a detached call borrowed the arguments its task would own.
	fn finish_detached(
		&self,
		raw: Option<BasicValueEnum<'ctx>>,
		ret: Repr,
		throws: bool,
		owned: &[Val<'ctx>],
	) -> Result<(), Error> {
		if let Some(raw) = raw {
			self.drop_raw(raw, ret, throws)?;
		}
		for value in owned.iter().rev() {
			self.emit_drop(*value)?;
		}
		Ok(())
	}

	/// Whether the call `node` is started detached: its task owns its
	/// arguments (`MODE_OWNS`), taken at the call (`calls.rs`).
	pub(crate) fn is_detached_start(&self, node: NodeId) -> bool {
		matches!(
			self.tasks.call_modes.get(&node),
			Some(CallMode::Start { detached: true, .. })
		)
	}

	/// An awaited or started call of a function (`calls.rs`), with its
	/// arguments: its async instance, or `None` for a plain call.
	pub(crate) fn task_call(
		&mut self,
		node: NodeId,
		function: &Function<'ctx>,
		arguments: &[BasicMetadataValueEnum<'ctx>],
		owned: &[Val<'ctx>],
		write_backs: &[WriteBack<'ctx>],
	) -> Result<Option<TaskCall<'ctx>>, Error> {
		let Some(mode) = self.tasks.call_modes.remove(&node) else {
			return Ok(None);
		};
		match mode {
			CallMode::Await => {
				let instance = self.async_instance(function)?;
				let frame = self.call_async(instance, arguments, 0)?;
				self.await_frame(frame, Some(node), false, write_backs)?;
				let raw = self.take_result(frame, function.ret, function.throws)?;
				Ok(Some(TaskCall::Result(raw)))
			}
			CallMode::Start {
				detached,
				immediate,
				task,
			} => {
				let (ret, throws) = (function.ret, function.throws);
				let eager = |this: &mut Self| -> Result<Option<PointerValue<'ctx>>, Error> {
					let call = this.builder.build_call(function.value, arguments, "")?;
					call.set_call_convention(FAST_CALLING_CONVENTION);
					let raw = call.try_as_basic_value().basic();
					let raw = if function.return_slot {
						let BasicMetadataValueEnum::PointerValue(pointer) =
							arguments[usize::from(function.lambda)]
						else {
							unreachable!("return slot")
						};
						Some(this.raw_from_return_slot(
							&this.builder,
							Slot { pointer, repr: ret },
							raw,
						)?)
					} else {
						raw
					};
					if detached {
						this.finish_detached(raw, ret, throws, owned)?;
						return Ok(None);
					}
					Ok(Some(this.finished_block(raw, ret, throws)?))
				};
				let lazy = |this: &mut Self| -> Result<Option<PointerValue<'ctx>>, Error> {
					let instance = this.async_instance(function)?;
					// awaited at once (A15), it reads its starter's boxes
					let mode = if immediate {
						0
					} else {
						this.started_mode(node, detached)
					};
					let frame = this.call_async(instance, arguments, mode)?;
					if !immediate {
						this.spawn_task(frame, detached)?;
					}
					Ok((!detached).then_some(frame))
				};
				let frame = match self.start_kind() {
					Some(true) => lazy(self)?,
					Some(false) => eager(self)?,
					None => self.by_blocking_depth(eager, lazy)?,
				};
				Ok(Some(TaskCall::Task(match frame {
					Some(frame) => self.fresh(Val::new(Repr::Task(task), frame)),
					None => Val::void(),
				})))
			}
		}
	}

	// ── await ─────────────────────────────────────────────────────────────

	/// The expression inside groups.
	pub(crate) fn ungrouped(&self, mut node: NodeId) -> NodeId {
		while let View::Group(inner) = self.view(node) {
			node = inner;
		}
		node
	}

	/// `await operand`. In an async instance, the pending `watch` blocks run
	/// (`fa_reactive_flush`) before each wait: of a task, or of a primitive.
	pub(crate) fn await_expression(
		&mut self,
		node: NodeId,
		operand: NodeId,
	) -> Result<Val<'ctx>, Error> {
		let Some(info) = self.analysis.awaits.get(&node).cloned() else {
			return Err(self.unsupported(node.index(), "this `await`"));
		};
		let operand = self.ungrouped(operand);
		let waits = self.tasks.asynchronous && self.in_coroutine();
		match info.kind {
			AwaitKind::Call => {
				if waits && info.suspends && matches!(self.view(operand), View::Call { .. }) {
					self.tasks.call_modes.insert(operand, CallMode::Await);
				}
				// awaited, a call that can't suspend is a plain call, not a
				// blocking one
				self.tasks.awaited_plain.insert(operand);
				let value = self.expr(operand);
				self.tasks.awaited_plain.remove(&operand);
				self.tasks.call_modes.remove(&operand);
				value
			}
			// a call through a function value: its async entry (async_value_call)
			AwaitKind::FunctionValue => {
				if waits && matches!(self.view(operand), View::Call { .. }) {
					self.tasks.call_modes.insert(operand, CallMode::Await);
				}
				let value = self.expr(operand);
				self.tasks.call_modes.remove(&operand);
				value
			}
			AwaitKind::Primitive(name) if waits => self.await_primitive(node, name, operand),
			AwaitKind::Primitive(_) => self.expr(operand),
			AwaitKind::Task => {
				let task_type = self.type_of(operand);
				let (result, ret, throws) = self.task_layout(task_type, operand)?;
				let value = if info.immediate_task {
					self.immediate_task(operand)?
				} else {
					self.expr(operand)?
				};
				if value.repr == Repr::Never {
					return Ok(value);
				}
				if waits && !self.is_direct_start(operand) {
					self.call_runtime("fa_reactive_flush", &[])?;
				}
				let (frame, owned) = self.take_task(value, operand)?;
				if info.cancelled {
					self.raise_if_cancelled(frame)?;
				}
				if waits {
					self.await_frame(frame, Some(node), true, &[])?;
				} else {
					// a blocking call: a finished block (A13)
					let done = self.frame_done(frame)?;
					let not_done = self.builder.build_not(done, "")?;
					self.guard(not_done, |this| this.call_noreturn("fa_task_stuck", &[]))?;
				}
				let raw = if owned {
					self.take_result(frame, ret, throws)?
				} else {
					// a parameter's task: its result taken, the frame left to
					// the caller, which drops it
					let promise = self.promise_of(frame)?;
					let raw = self.load_promise_raw(promise, ret, throws)?;
					self.clear_result_flag(promise)?;
					raw
				};
				if let (TypeId::NEVER, Some(error)) = (result, raw) {
					self.raise(error.into_pointer_value())?;
					return Ok(Val::never());
				}
				self.raw_to_value(raw, ret, throws)
			}
		}
	}

	/// Whether `start f()` awaited is a direct call (A15): no flush point.
	fn is_direct_start(&self, operand: NodeId) -> bool {
		let View::Start(call) = self.view(operand) else {
			return false;
		};
		self.analysis
			.call(self.ungrouped(call))
			.is_some_and(|call| {
				matches!(call.callee, Callee::Function(declaration)
				if self.analysis.async_summaries.get(&declaration).is_some_and(|summary| summary.suspends))
			})
	}

	/// The task-returning operand of an `await` (A15): `start f()` runs at
	/// once, `Task.all(…)` too, without the queue.
	fn immediate_task(&mut self, operand: NodeId) -> Result<Val<'ctx>, Error> {
		let previous = self.tasks.immediate.replace(operand);
		let value = self.expr(operand);
		self.tasks.immediate = previous;
		value
	}

	/// Takes a task value out of what holds it (an `await` consumes it), and
	/// whether the `await` owns its frame now: a temporary, a local, a field
	/// or an element (the place gives it up: null), not a parameter (its
	/// caller's place keeps it, and drops it).
	fn take_task(
		&mut self,
		value: Val<'ctx>,
		operand: NodeId,
	) -> Result<(PointerValue<'ctx>, bool), Error> {
		let frame = value.value.expect("a task").into_pointer_value();
		self.give_task(value, operand, false)?;
		Ok((frame, true))
	}

	/// A task moves out of what holds it (`concurrency.md`: a task can't be
	/// copied): a temporary is unregistered, a place (a local, a parameter,
	/// a field, an item) gives it up (null, which its drop skips). For an
	/// `await`, an argument (the callee owns its task parameters), a
	/// returned or stored value.
	pub(crate) fn give_task(
		&mut self,
		value: Val<'ctx>,
		operand: NodeId,
		owns: bool,
	) -> Result<Val<'ctx>, Error> {
		let mut inner = operand;
		while let View::Group(group) = self.view(inner) {
			inner = group;
		}
		// a value without a task the callee `owns`: moved or copied
		if !self
			.types()
			.consumes_parameter(self.concrete_type(self.type_of(inner)))
		{
			return Ok(match owns {
				true => self.fresh(self.take(value, Some(operand))?),
				false => value,
			});
		}
		if !self.is_temporary(value)
			&& self.is_place(inner)
			&& let Ok(slot) = self.place(inner)
			&& slot.repr == value.repr
		{
			self.give_up_place(inner, slot)?;
			return Ok(value);
		}
		self.take(value, Some(operand))
	}

	/// Raises `Cancelled` when the task was cancelled (it is 1).
	fn raise_if_cancelled(&mut self, frame: PointerValue<'ctx>) -> Result<(), Error> {
		let cancelled = self.is_cancelled(frame)?;
		let error = self.builtin_error("Cancelled");
		self.guard(cancelled, |this| this.raise(error))
	}

	fn is_cancelled(&self, frame: PointerValue<'ctx>) -> Result<IntValue<'ctx>, Error> {
		let address = self.builder.build_ptr_to_int(frame, self.usize, "")?;
		Ok(self.builder.build_int_compare(
			IntPredicate::EQ,
			address,
			self.usize.const_int(1, false),
			"",
		)?)
	}

	/// A constant box of a built-in error without data (`Cancelled`).
	pub(super) fn builtin_error(&self, name: &str) -> PointerValue<'ctx> {
		let id = fa_analyzer::builtins::errors::ERRORS
			.iter()
			.position(|error| error.name == name)
			.map_or(0, |index| index as u64 + 1);
		self.constant_box(id)
	}

	fn constant_box(&self, id: u64) -> PointerValue<'ctx> {
		let i64 = self.context.i64_type();
		let ty = self.context.struct_type(&[i64.into()], false);
		let global = self.module.add_global(ty, None, "fa.member");
		global.set_initializer(&ty.const_named_struct(&[i64.const_int(id, false).into()]));
		global.set_constant(true);
		global.set_linkage(Linkage::Private);
		global.as_pointer_value()
	}

	// ── start ─────────────────────────────────────────────────────────────

	/// `start f()`, `start do { … }`.
	pub(crate) fn start_expression(
		&mut self,
		node: NodeId,
		operand: NodeId,
	) -> Result<Val<'ctx>, Error> {
		let Some(info) = self.analysis.starts.get(&node).cloned() else {
			return Err(self.unsupported(node.index(), "this `start`"));
		};
		if info.detached && self.pending_receiver.is_none() {
			let location = self.c_string(&self.location(node.index()));
			self.call_runtime("fa_check_detached_start", &[location.into()])?;
		}
		let call = self.ungrouped(operand);
		if self.pending_receiver.is_none()
			&& let View::Call { callee, .. } = self.view(call)
			&& let View::OptionalAccess { target, members } = self.view(callee)
		{
			return self.optional_invocation(node, target, members, |this| {
				this.start_expression(node, operand)
			});
		}
		let immediate = self.tasks.immediate == Some(node);
		self.tasks.immediate = None;
		let task = self.without_none(self.type_of(node));
		if let Some(block) = info.block {
			return self.start_do(node, block, &info, immediate);
		}
		let call = self.ungrouped(operand);
		if !matches!(self.view(call), View::Call { .. }) {
			return Err(self.unsupported(node.index(), "starting this expression"));
		}
		self.tasks.call_modes.insert(
			call,
			CallMode::Start {
				detached: info.detached,
				immediate,
				task,
			},
		);
		let value = self.expr(call)?;
		if self.tasks.call_modes.remove(&call).is_none() || value.repr == Repr::Never {
			return Ok(value);
		}
		// not a direct call of a function (a function value, a built-in):
		// it ran at once, its value is the result of a finished task
		if info.detached {
			return Ok(Val::void());
		}
		let (_, ret, throws) = self.task_layout(task, node)?;
		let owned = if value.repr.has_value() {
			self.owned_as(value, ret, Some(call))?
		} else {
			value
		};
		let raw = self.raw_of_value(owned, ret, throws)?;
		let block = self.finished_block(raw, ret, throws)?;
		Ok(self.fresh(Val::new(Repr::Task(task), block)))
	}

	/// The locals a `start do` uses, declared outside of it (the
	/// module-level ones are globals), and their places.
	fn start_captures(
		&mut self,
		block: NodeId,
		node: NodeId,
	) -> Result<Vec<(SymbolId, Slot<'ctx>)>, Error> {
		use fa_analyzer::symbols::Resolution;
		let span = self.tree.spans[block.index()];
		let mut symbols = Vec::new();
		let mut stack = vec![block.index()];
		while let Some(current) = stack.pop() {
			if let Resolution::Local(symbol) = self.analysis.resolution(NodeId::new(current)) {
				let data = self.analysis.symbols.symbol(symbol);
				let variable = !matches!(
					data.kind,
					SymbolKind::Function
						| SymbolKind::Type
						| SymbolKind::Namespace
						| SymbolKind::TypeParameter
						| SymbolKind::Test
				);
				let declared = self.tree.spans[data.decl_node.index()];
				let outside = declared.start < span.start || declared.start >= span.end;
				if variable && outside && !symbols.contains(&symbol) {
					symbols.push(symbol);
				}
			}
			self.tree.nodes[current].for_each_child(|child| stack.push(child));
		}
		for symbol in self.named_functions_captures(block) {
			if !symbols.contains(&symbol) {
				symbols.push(symbol);
			}
		}
		symbols.sort();
		let mut captures = Vec::new();
		for symbol in symbols {
			let module_level = self
				.owner_of_scope(self.analysis.symbols.symbol(symbol).scope)
				.is_none();
			if self.shared.contains_key(&symbol)
				|| self.global_slots.contains_key(&symbol)
				|| (self.is_derived(symbol) && module_level)
			{
				// read where it is: its observer's slot is a global
				continue;
			}
			let repr = self.repr_of(self.analysis.symbols.symbol(symbol).ty, node.index())?;
			let pointer = self.captured_address(symbol, node)?;
			captures.push((symbol, Slot { pointer, repr }));
		}
		Ok(captures)
	}

	/// `start do { … }`: a coroutine of its block, given the places of the
	/// locals it uses (copies of them when detached); in a blocking call,
	/// the block runs at once.
	fn start_do(
		&mut self,
		node: NodeId,
		block: NodeId,
		info: &StartInfo,
		immediate: bool,
	) -> Result<Val<'ctx>, Error> {
		let task = self.type_of(node);
		let (ret, throws) = match self.task_layout(task, node) {
			Ok((_, ret, throws)) => (ret, throws),
			Err(_) if info.detached => (Repr::Void, false),
			Err(error) => return Err(error),
		};
		let detached = info.detached;
		let eager = |this: &mut Self| -> Result<Option<PointerValue<'ctx>>, Error> {
			let raw = this.inline_task_block(block, ret, throws)?;
			if detached {
				if let Some(raw) = raw {
					this.drop_raw(raw, ret, throws)?;
				}
				return Ok(None);
			}
			Ok(Some(this.finished_block(raw, ret, throws)?))
		};
		let lazy = |this: &mut Self| -> Result<Option<PointerValue<'ctx>>, Error> {
			let captures = this.start_captures(block, node)?;
			if detached && captures.iter().any(|&(symbol, _)| this.is_derived(symbol)) {
				// its observer computes from the locals of a function that may
				// have returned when the task runs
				return Err(this.unsupported(
					node.index(),
					"a detached task that reads a `derived` value of its function",
				));
			}
			// the sources of the starter's parameters it borrows, as an
			// observer's (a copy has none)
			let mut sources = Vec::new();
			if !detached {
				for &(symbol, _) in &captures {
					if let Some(slot) = this.held_source_slot(symbol)? {
						sources.push((symbol, slot));
					}
				}
			}
			let function =
				this.start_do_function(node, block, &captures, &sources, ret, throws, detached)?;
			let mut arguments: Vec<BasicMetadataValueEnum<'ctx>> = Vec::new();
			for (_, slot) in &captures {
				if detached {
					let value = this.load(*slot)?;
					let value = this.emit_copy(value)?;
					arguments.push(value.value.expect("a value").into());
				} else {
					arguments.push(slot.pointer.into());
				}
			}
			arguments.extend(
				sources
					.iter()
					.map(|&(_, slot)| BasicMetadataValueEnum::from(slot)),
			);
			let mode = if immediate { MODE_TASK } else { MODE_LAZY };
			let frame = this.call_async(function, &arguments, mode)?;
			if !immediate {
				let flag = this
					.context
					.i32_type()
					.const_int(u64::from(detached), false);
				this.call_runtime("fa_task_spawn", &[frame.into(), flag.into()])?;
			}
			Ok((!detached).then_some(frame))
		};
		let frame = match self.start_kind() {
			Some(true) => lazy(self)?,
			Some(false) => eager(self)?,
			None => self.by_blocking_depth(eager, lazy)?,
		};
		Ok(match frame {
			Some(frame) => self.fresh(Val::new(Repr::Task(task), frame)),
			None => Val::void(),
		})
	}

	/// The block of a `start do` run at once: its raw result (its errors
	/// caught into it).
	fn inline_task_block(
		&mut self,
		block: NodeId,
		ret: Repr,
		throws: bool,
	) -> Result<Option<BasicValueEnum<'ctx>>, Error> {
		let raw_type = self.raw_type(ret, throws);
		let slot = match raw_type {
			Some(ty) => Some(self.alloca_type(ty, "task_result")?),
			None => None,
		};
		let error_slot = self.alloca(Repr::Union, "task_error")?;
		let handler = self.append_block("task_error");
		let after = self.append_block("task_done");
		let mark = self.mark();
		self.frame_mut()
			.catches
			.push((handler, Some(error_slot.pointer), mark));
		let target = ret.has_value().then_some(ret);
		let value = self.region(target, block, |this| this.block(block, ret.has_value()));
		self.frame_mut().catches.pop();
		let value = value?;
		if value.repr != Repr::Never && !self.builder_terminated() {
			let raw = self.raw_of_value(value, ret, throws)?;
			if let (Some(slot), Some(raw)) = (slot, raw) {
				self.builder.build_store(slot, raw)?;
			}
			self.builder.build_unconditional_branch(after)?;
		}
		self.builder.position_at_end(handler);
		if throws {
			let error = self
				.builder
				.build_load(self.pointer_type(), error_slot.pointer, "")?
				.into_pointer_value();
			let raw = self.raw_of_error(error, ret)?;
			if let Some(slot) = slot {
				self.builder.build_store(slot, raw)?;
			}
			self.builder.build_unconditional_branch(after)?;
		} else {
			self.builder.build_unreachable()?;
		}
		self.builder.position_at_end(after);
		Ok(match (slot, raw_type) {
			(Some(slot), Some(ty)) => Some(self.builder.build_load(ty, slot, "")?),
			_ => None,
		})
	}

	fn builder_terminated(&self) -> bool {
		self.builder
			.get_insert_block()
			.is_none_or(|block| block.get_terminator().is_some())
	}

	/// The coroutine of a `start do`: `ptr (captures…, sources…, i32 mode)`.
	#[allow(clippy::too_many_arguments)]
	fn start_do_function(
		&mut self,
		node: NodeId,
		block: NodeId,
		captures: &[(SymbolId, Slot<'ctx>)],
		sources: &[(SymbolId, PointerValue<'ctx>)],
		ret: Repr,
		throws: bool,
		detached: bool,
	) -> Result<FunctionValue<'ctx>, Error> {
		let pointer = self.pointer_type();
		let mut params: Vec<BasicMetadataTypeEnum<'ctx>> = Vec::new();
		for (_, slot) in captures {
			params.push(if detached {
				self.llvm_type(slot.repr).into()
			} else {
				pointer.into()
			});
		}
		params.extend(sources.iter().map(|_| BasicMetadataTypeEnum::from(pointer)));
		params.push(self.context.i32_type().into());
		let function = self.module.add_function(
			"fa.start_do.async",
			pointer.fn_type(&params, false),
			Some(Linkage::Internal),
		);
		function.set_call_conventions(FAST_CALLING_CONVENTION);
		self.runtime.add_attributes(function, &["nounwind"]);
		let name = format!("a `start do` block at {}", self.location(node.index()));
		self.nested_function(function, ret, |this| {
			this.frame_mut().throws = throws;
			let mode = function.get_last_param().expect("a mode").into_int_value();
			this.begin_coroutine(ret, throws, mode, true, false, name)?;
			for (index, (symbol, slot)) in captures.iter().enumerate() {
				let parameter = function.get_nth_param(index as u32).expect("a capture");
				if detached {
					let own = this.captured_copy_slot(*symbol, slot.repr)?;
					this.builder.build_store(own.pointer, parameter)?;
					this.slots.insert(*symbol, own);
					if this.needs_drop(own.repr) {
						this.cleanups.borrow_mut().push(Cleanup::Local(own));
					}
				} else {
					let mut pointer = parameter.into_pointer_value();
					// A returned block outlives a read-only parameter's slot
					// or a thunk's slot for a changed union or variadic array.
					// Only a reader needs its own copy of the block.
					let (read, variadic) = this.parameter_access(*symbol).unwrap_or_default();
					let block_parameter = holds_block(variadic, slot.repr)
						&& matches!(
							this.analysis.symbols.symbol(*symbol).kind,
							SymbolKind::Parameter { .. } | SymbolKind::SelfParameter
						);
					if read || block_parameter {
						let copy = this.context.bool_type().const_all_ones();
						pointer = this
							.snapshot_parameter(Slot { pointer, ..*slot }, copy)?
							.0
							.pointer;
						if read && block_parameter {
							this.own_block(Slot { pointer, ..*slot }, copy)?;
						}
					}
					this.bind_captured_address(*symbol, pointer, slot.repr)?;
				}
			}
			for (index, (symbol, _)) in sources.iter().enumerate() {
				let parameter = function.get_nth_param((captures.len() + index) as u32);
				// The source survives a returned task, the starter's slot does not.
				let from = parameter.expect("a source").into_pointer_value();
				let source = this.builder.build_load(pointer, from, "")?;
				let slot = this.alloca_type(pointer.into(), "captured_source")?;
				this.builder.build_store(slot, source)?;
				this.param_sources.insert(*symbol, slot);
			}
			this.lazy_suspend(mode, |_| Ok(()))?;
			let value = this.block(block, ret.has_value())?;
			this.build_return(value, block)?;
			this.cleanups.borrow_mut().clear();
			this.end_coroutine()
		})?;
		Ok(function)
	}

	/// Lowers another function from inside the current one (a `start do`,
	/// a combinator), then comes back.
	fn nested_function(
		&mut self,
		function: FunctionValue<'ctx>,
		ret: Repr,
		body: impl FnOnce(&mut Self) -> Result<(), Error>,
	) -> Result<(), Error> {
		let resume = self.builder.get_insert_block().expect("a block");
		let outer = self.frame.take();
		let owner = outer.as_ref().and_then(|frame| frame.owner);
		let saved_slots = std::mem::take(&mut self.slots);
		let saved_owned = std::mem::take(&mut self.owned_locals);
		// the reactive values of the outer function are captured, if read;
		// its parameters' sources are slots of its frame
		let reactive = self.enter_reactive_values();
		let saved_params = std::mem::take(&mut self.param_sources);
		self.begin_function(function, ret, owner);
		let result = body(self);
		let ended = self.end_function();
		self.frame = outer;
		self.slots = saved_slots;
		self.owned_locals = saved_owned;
		self.leave_reactive_values(reactive);
		self.param_sources = saved_params;
		self.builder.position_at_end(resume);
		result?;
		ended
	}

	// ── built-ins ─────────────────────────────────────────────────────────

	/// The built-ins of tasks called as plain calls: `Task.yield()` and
	/// `sleep` blocking, `task.cancel()`, the combinators.
	pub(crate) fn task_builtin(
		&mut self,
		node: NodeId,
		path: &str,
		info: &CallInfo,
	) -> Result<Val<'ctx>, Error> {
		match path {
			// in a blocking call, nothing to let run
			"Task.yield" => Ok(Val::void()),
			"std.time.sleep" => {
				let Some(Argument::Given(argument)) = info.arguments.first() else {
					return Err(self.unsupported(node.index(), path));
				};
				let milliseconds = self.expr(*argument)?;
				if milliseconds.repr == Repr::Never {
					return Ok(milliseconds);
				}
				let milliseconds =
					self.convert(milliseconds, Repr::Int(IntRepr::I64), argument.index())?;
				self.call_runtime("fa_sleep", &[milliseconds.int().into()])?;
				Ok(Val::void())
			}
			"Task#cancel" => {
				let Some(place) = self.receiver_place(node)? else {
					return Err(self.unsupported(node.index(), path));
				};
				let frame = self
					.builder
					.build_load(self.pointer_type(), place.pointer, "")?
					.into_pointer_value();
				self.build_task_drop(&self.builder, frame)?;
				let cancelled = self.builder.build_int_to_ptr(
					self.usize.const_int(1, false),
					self.pointer_type(),
					"",
				)?;
				self.builder.build_store(place.pointer, cancelled)?;
				Ok(Val::void())
			}
			"Task.all" | "Task.any" | "Task.settled" => self.combinator(node, path, info),
			_ => Err(self.unsupported(node.index(), path)),
		}
	}

	// ── primitives awaited in an async instance ───────────────────────────

	/// `await sleep(…)`, `await Task.yield()`, `await mutex.lock()`, `await
	/// channel.send(…)`, `await channel.receive()`.
	fn await_primitive(
		&mut self,
		node: NodeId,
		name: &str,
		call: NodeId,
	) -> Result<Val<'ctx>, Error> {
		let coroutine = self.coroutine().expect("a coroutine");
		let handle = coroutine.handle;
		match name {
			"Task.yield" => {
				self.call_runtime("fa_reactive_flush", &[])?;
				self.call_runtime("fa_task_yield", &[handle.into()])?;
				self.suspend(Some(node), |_| Ok(()))?;
				Ok(Val::void())
			}
			"sleep" | "std.time.sleep" => {
				let Some(info) = self.analysis.call(call).cloned() else {
					return Err(self.unsupported(node.index(), "this `sleep`"));
				};
				let Some(Argument::Given(argument)) = info.arguments.first() else {
					return Err(self.unsupported(node.index(), "this `sleep`"));
				};
				let milliseconds = self.expr(*argument)?;
				if milliseconds.repr == Repr::Never {
					return Ok(milliseconds);
				}
				let milliseconds =
					self.convert(milliseconds, Repr::Int(IntRepr::I64), argument.index())?;
				let wait = self.words(WAIT_WORDS, "wait")?;
				self.call_runtime("fa_reactive_flush", &[])?;
				self.call_runtime(
					"fa_sleep_async",
					&[wait.into(), handle.into(), milliseconds.int().into()],
				)?;
				self.suspend(Some(node), |this| {
					this.call_runtime("fa_timer_cancel", &[wait.into()])
				})?;
				Ok(Val::void())
			}
			"Mutex.lock" => self.await_lock(node, call),
			"Channel.send" => self.await_send(node, call),
			"Channel.receive" => self.await_receive(node, call),
			// waits for room in the pool's queue
			"WorkerPool.submit" => {
				let Some(info) = self.analysis.call(call).cloned() else {
					return Err(self.unsupported(node.index(), "this `submit`"));
				};
				let value = self.pool_submit(call, &info, true);
				self.flushed(value)
			}
			// std.fs, std.net (io.rs)
			"File.readText" | "File.read" | "File.writeText" | "File.write"
			| "TcpListener.accept" | "TcpStream.connect" | "TcpStream.read" | "TcpStream.write" => {
				self.await_io(node, name, call)
			}
			// a call on a worker's thread
			"worker" => {
				self.tasks.call_modes.insert(call, CallMode::Await);
				let value = self.expr(call);
				self.tasks.call_modes.remove(&call);
				self.flushed(value)
			}
			_ => {
				let value = self.expr(call);
				self.flushed(value)
			}
		}
	}

	/// The value of a worker's call, after the pending `watch` blocks run.
	fn flushed(&mut self, value: Result<Val<'ctx>, Error>) -> Result<Val<'ctx>, Error> {
		let value = value?;
		if value.repr != Repr::Never {
			self.call_runtime("fa_reactive_flush", &[])?;
		}
		Ok(value)
	}

	/// Branches on the result of an `fa_*_async`: `ready` at once, the
	/// suspension otherwise (whose `on_destroy` cancels the wait), then the
	/// status of the wait: `done` when handed over, `closed` otherwise.
	fn await_wait(
		&mut self,
		node: NodeId,
		result: IntValue<'ctx>,
		wait: PointerValue<'ctx>,
		on_destroy: impl FnOnce(&mut Self) -> Result<(), Error>,
	) -> Result<(BasicBlock<'ctx>, BasicBlock<'ctx>), Error> {
		let i32 = self.context.i32_type();
		let done = self.append_block("wait_done");
		let closed = self.append_block("wait_closed");
		let waiting = self.append_block("waiting");
		self.builder.build_switch(
			result,
			waiting,
			&[
				(i32.const_int(AWAIT_READY, false), done),
				(i32.const_int(AWAIT_CLOSED, false), closed),
			],
		)?;
		self.builder.position_at_end(waiting);
		self.suspend(Some(node), on_destroy)?;
		let status = self
			.runtime_value("fa_wait_status", &[wait.into()])?
			.into_int_value();
		let handed = self.builder.build_int_compare(
			IntPredicate::EQ,
			status,
			i32.const_int(WAIT_DONE, false),
			"",
		)?;
		self.builder
			.build_conditional_branch(handed, done, closed)?;
		Ok((done, closed))
	}

	/// The handle of a method call's receiver (a mutex, a channel).
	fn sync_receiver(
		&mut self,
		call: NodeId,
	) -> Result<Option<(PointerValue<'ctx>, TypeId)>, Error> {
		let receiver = self.receiver(call)?;
		if receiver.repr == Repr::Never {
			return Ok(None);
		}
		let Repr::Sync(ty) = receiver.repr else {
			return Err(self.unsupported(call.index(), "this receiver"));
		};
		Ok(Some((
			receiver.value.expect("a handle").into_pointer_value(),
			ty,
		)))
	}

	/// `await mutex.lock()`: the guard, the lock handed over in line.
	fn await_lock(&mut self, node: NodeId, call: NodeId) -> Result<Val<'ctx>, Error> {
		let Some((block, _)) = self.sync_receiver(call)? else {
			return Ok(Val::never());
		};
		// A watch can replace the last handle before the lock takes its own reference.
		self.call_runtime("fa_shared_retain", &[block.into()])?;
		self.call_runtime("fa_reactive_flush", &[])?;
		let handle = self.coroutine().expect("a coroutine").handle;
		let wait = self.words(WAIT_WORDS, "wait")?;
		let site = format!("Mutex.lock at {}", self.location(call.index()));
		let site = self.c_string(&site);
		let result = self
			.runtime_value(
				"fa_mutex_lock_async",
				&[block.into(), wait.into(), handle.into(), site.into()],
			)?
			.into_int_value();
		self.call_runtime("fa_shared_release", &[block.into()])?;
		let (done, closed) = self.await_wait(node, result, wait, |this| {
			this.call_runtime("fa_mutex_cancel", &[block.into(), wait.into()])
		})?;
		self.builder.position_at_end(closed);
		self.builder.build_unreachable()?;
		self.builder.position_at_end(done);
		let guard_type = self.type_of(call);
		Ok(self.fresh(Val::new(Repr::Sync(guard_type), block)))
	}

	/// `await channel.send(value)`: sent at once, or handed over in line;
	/// `ChannelClosed` when the channel is closed (the value dropped).
	fn await_send(&mut self, node: NodeId, call: NodeId) -> Result<Val<'ctx>, Error> {
		let Some((block, channel_type)) = self.sync_receiver(call)? else {
			return Ok(Val::never());
		};
		let Some((_, item)) = self.sync_kind(channel_type) else {
			return Err(self.unsupported(call.index(), "this channel"));
		};
		let item_repr = self.item_repr(item, call)?;
		let Some(info) = self.analysis.call(call).cloned() else {
			return Err(self.unsupported(call.index(), "this `send`"));
		};
		let Some(argument) = info.arguments.iter().find_map(|argument| match argument {
			Argument::Given(value) => Some(*value),
			_ => None,
		}) else {
			return Err(self.unsupported(call.index(), "this `send`"));
		};
		let value = self.expr(argument)?;
		if value.repr == Repr::Never {
			return Ok(value);
		}
		// the channel owns what it receives
		let value = self.owned_as(value, item_repr, Some(argument))?;
		let slot = self.alloca(item_repr, "sent")?;
		if let Some(raw) = value.value {
			self.builder.build_store(slot.pointer, raw)?;
		}
		self.call_runtime("fa_reactive_flush", &[])?;
		let handle = self.coroutine().expect("a coroutine").handle;
		let wait = self.words(WAIT_WORDS, "wait")?;
		let site = format!("Channel.send at {}", self.location(call.index()));
		let site = self.c_string(&site);
		let result = self
			.runtime_value(
				"fa_channel_send_async",
				&[
					block.into(),
					slot.pointer.into(),
					wait.into(),
					handle.into(),
					site.into(),
				],
			)?
			.into_int_value();
		let i32 = self.context.i32_type();
		let (done, closed) = self.await_wait(node, result, wait, |this| {
			let status = this
				.runtime_value("fa_channel_cancel", &[wait.into()])?
				.into_int_value();
			let sent = this.builder.build_int_compare(
				IntPredicate::EQ,
				status,
				i32.const_int(WAIT_DONE, false),
				"",
			)?;
			let kept = this.append_block("send_cancelled");
			let after = this.append_block("send_cancel_done");
			this.builder.build_conditional_branch(sent, after, kept)?;
			this.builder.position_at_end(kept);
			let left = this.load(slot)?;
			this.emit_drop(left)?;
			this.builder.build_unconditional_branch(after)?;
			this.builder.position_at_end(after);
			Ok(())
		})?;
		self.builder.position_at_end(closed);
		let left = self.load(slot)?;
		self.emit_drop(left)?;
		let callee_type = match self.view(call) {
			View::Call { callee, .. } => self.type_of(callee),
			_ => TypeId::UNKNOWN,
		};
		match self.channel_closed_error(callee_type, call)? {
			Some(error) => self.raise(error)?,
			None => {
				self.builder.build_unconditional_branch(done)?;
			}
		}
		self.builder.position_at_end(done);
		Ok(Val::void())
	}

	/// `await channel.receive()`: the next value, or `none` once the
	/// channel is closed and empty.
	fn await_receive(&mut self, node: NodeId, call: NodeId) -> Result<Val<'ctx>, Error> {
		let Some((block, channel_type)) = self.sync_receiver(call)? else {
			return Ok(Val::never());
		};
		let Some((_, item)) = self.sync_kind(channel_type) else {
			return Err(self.unsupported(call.index(), "this channel"));
		};
		let item_repr = self.item_repr(item, call)?;
		let repr = self.node_repr(call)?;
		let Repr::Optional(scalar) = repr else {
			return Err(self.unsupported(call.index(), "this `receive`"));
		};
		let slot = self.alloca(item_repr, "received")?;
		self.call_runtime("fa_reactive_flush", &[])?;
		let handle = self.coroutine().expect("a coroutine").handle;
		let wait = self.words(WAIT_WORDS, "wait")?;
		let site = format!("Channel.receive at {}", self.location(call.index()));
		let site = self.c_string(&site);
		let result = self
			.runtime_value(
				"fa_channel_receive_async",
				&[
					block.into(),
					slot.pointer.into(),
					wait.into(),
					handle.into(),
					site.into(),
				],
			)?
			.into_int_value();
		let i32 = self.context.i32_type();
		let (done, closed) = self.await_wait(node, result, wait, |this| {
			let status = this
				.runtime_value("fa_channel_cancel", &[wait.into()])?
				.into_int_value();
			let got = this.builder.build_int_compare(
				IntPredicate::EQ,
				status,
				i32.const_int(WAIT_DONE, false),
				"",
			)?;
			let drop = this.append_block("receive_cancelled");
			let after = this.append_block("receive_cancel_done");
			this.builder.build_conditional_branch(got, drop, after)?;
			this.builder.position_at_end(drop);
			let received = this.load(slot)?;
			this.emit_drop(received)?;
			this.builder.build_unconditional_branch(after)?;
			this.builder.position_at_end(after);
			Ok(())
		})?;
		let join = self.append_block("received_or_not");
		self.builder.position_at_end(done);
		let loaded = self.load(slot)?;
		let value = self.convert(loaded, scalar.repr(), call.index())?;
		let ty = self.llvm_type(repr);
		let present = self.context.bool_type().const_int(1, false);
		let pair = self.pack_optional(
			&self.builder,
			scalar,
			present,
			value.value.expect("a value"),
		)?;
		let done_end = self.builder.get_insert_block().expect("a block");
		self.builder.build_unconditional_branch(join)?;
		self.builder.position_at_end(closed);
		self.builder.build_unconditional_branch(join)?;
		self.builder.position_at_end(join);
		let phi = self.builder.build_phi(ty, "")?;
		let none = super::zero_of(ty);
		phi.add_incoming(&[(&pair, done_end), (&none, closed)]);
		Ok(self.fresh(Val::new(repr, phi.as_basic_value())))
	}

	// ── the coop budget (A2) ──────────────────────────────────────────────

	/// At each iteration of loop `node` of an async instance, if the
	/// analyzer flags it `YIELDS`: spends a unit of the coop budget; when
	/// spent and the turn lasted more than 2 ms, the task yields.
	pub(crate) fn coop_point(&mut self, node: NodeId) -> Result<(), Error> {
		let Some(coroutine) = self.coroutine() else {
			return Ok(());
		};
		if !coroutine.coop
			|| !self.tasks.asynchronous
			|| !self.analysis.has_flags(node, NodeFlags::YIELDS)
		{
			return Ok(());
		}
		let i32 = self.context.i32_type();
		let budget = self.runtime_global("fa_coop_budget")?;
		let value = self
			.builder
			.build_load(i32, budget, "budget")?
			.into_int_value();
		let value = self
			.builder
			.build_int_sub(value, i32.const_int(1, false), "")?;
		self.builder.build_store(budget, value)?;
		let spent =
			self.builder
				.build_int_compare(IntPredicate::SLE, value, i32.const_zero(), "spent")?;
		let check = self.append_block("budget_spent");
		let yields = self.append_block("coop_yield");
		let go_on = self.append_block("coop_go_on");
		let branch = self.builder.build_conditional_branch(spent, check, go_on)?;
		let weights = self.context.metadata_node(&[
			self.context.metadata_string("branch_weights").into(),
			i32.const_int(1, false).into(),
			i32.const_int(127, false).into(),
		]);
		branch
			.set_metadata(weights, self.context.get_kind_id("prof"))
			.map_err(|error| Error::Llvm(error.to_string()))?;
		self.builder.position_at_end(check);
		let must = self
			.runtime_value("fa_coop_back_edge", &[])?
			.into_int_value();
		let must = self
			.builder
			.build_int_compare(IntPredicate::NE, must, i32.const_zero(), "")?;
		self.builder.build_conditional_branch(must, yields, go_on)?;
		self.builder.position_at_end(yields);
		self.call_runtime("fa_task_yield", &[coroutine.handle.into()])?;
		self.suspend(None, |_| Ok(()))?;
		self.builder.build_unconditional_branch(go_on)?;
		self.builder.position_at_end(go_on);
		Ok(())
	}

	// ── Task.all, Task.any, Task.settled ──────────────────────────────────

	/// `Task.all(tasks)`, `Task.any(tasks)`, `Task.settled(tasks)`: a task
	/// joining the tasks (moved in). In a blocking call, they are finished
	/// blocks, joined at once.
	fn combinator(
		&mut self,
		node: NodeId,
		path: &str,
		info: &CallInfo,
	) -> Result<Val<'ctx>, Error> {
		let Some(Argument::Given(argument)) = info.arguments.first().cloned() else {
			return Err(self.unsupported(node.index(), path));
		};
		self.tasks.immediate = None;
		let tasks = self.expr(argument)?;
		if tasks.repr == Repr::Never {
			return Ok(tasks);
		}
		let Repr::Array(item) = tasks.repr else {
			return Err(self.unsupported(node.index(), "these tasks"));
		};
		let tasks = self.take(tasks, Some(argument))?;
		let array = tasks.value.expect("an array").into_pointer_value();
		let task = self.type_of(node);
		let (_, ret, throws) = self.task_layout(task, node)?;
		let kind = path.trim_start_matches("Task.");
		let frame = if self.tasks.asynchronous
			&& !matches!(self.frame().task, FrameTask::Blocking { .. })
		{
			// Register now: an already cancelled member precedes any pending one.
			let function = self.join_function(node, kind, item, task, ret, throws)?;
			self.call_async(function, &[array.into()], MODE_TASK)?
		} else {
			let raw = self.join_body(node, kind, array, item, ret, throws, None)?;
			self.finished_block(raw, ret, throws)?
		};
		Ok(self.fresh(Val::new(Repr::Task(task), frame)))
	}

	/// The coroutine of a combinator: `ptr (ptr tasks, i32 mode)`.
	fn join_function(
		&mut self,
		node: NodeId,
		kind: &str,
		item: TypeId,
		task: TypeId,
		ret: Repr,
		throws: bool,
	) -> Result<FunctionValue<'ctx>, Error> {
		let generic = !self.bindings.borrow().is_empty();
		let key = format!("{kind}.{item:?}.{task:?}.{}", self.file.0);
		if !generic && let Some(function) = self.tasks.joins.get(&key) {
			return Ok(*function);
		}
		let pointer = self.pointer_type();
		let function = self.module.add_function(
			&format!("fa.task_{kind}.async"),
			pointer.fn_type(&[pointer.into(), self.context.i32_type().into()], false),
			Some(Linkage::Internal),
		);
		function.set_call_conventions(FAST_CALLING_CONVENTION);
		self.runtime.add_attributes(function, &["nounwind"]);
		if !generic {
			self.tasks.joins.insert(key, function);
		}
		let kind = kind.to_string();
		self.nested_function(function, ret, |this| {
			this.frame_mut().throws = throws;
			let array = function
				.get_nth_param(0)
				.expect("the tasks")
				.into_pointer_value();
			let mode = function.get_nth_param(1).expect("a mode").into_int_value();
			this.begin_coroutine(ret, throws, mode, false, false, format!("Task.{kind}"))?;
			let handle = this.coroutine().expect("a coroutine").handle;
			let raw = this.join_body(node, &kind, array, item, ret, throws, Some(handle))?;
			this.return_raw(raw)?;
			this.end_coroutine()
		})?;
		Ok(function)
	}

	/// Joins the tasks of an array (owned, dropped at the end): in a
	/// coroutine (`frame`), waits for them; else they must be done. The raw
	/// result of the combinator.
	#[allow(clippy::too_many_arguments)]
	fn join_body(
		&mut self,
		node: NodeId,
		kind: &str,
		array: PointerValue<'ctx>,
		item: TypeId,
		ret: Repr,
		throws: bool,
		frame: Option<PointerValue<'ctx>>,
	) -> Result<Option<BasicValueEnum<'ctx>>, Error> {
		let i64 = self.context.i64_type();
		let pointer = self.pointer_type();
		let tasks = Val::new(Repr::Array(item), array);
		let (value, task_ret, _) = self.task_layout(item, node)?;
		// Every promise has room for the join's errors, including cancellation.
		let task_throws =
			throws || matches!(ret, Repr::Array(outcome) if kind == "settled" && outcome != value);
		let layout = (value, task_ret, task_throws);
		let join = self.words(JOIN_WORDS, "join")?;
		self.call_runtime("fa_join_init", &[join.into()])?;
		let (items, length) = self.array_parts(array)?;
		let task_repr = Repr::Task(item);
		// every task joins
		let index = self.alloca(Repr::Int(IntRepr::I64), "index")?;
		self.builder.build_store(index.pointer, i64.const_zero())?;
		let add_test = self.append_block("join_add");
		let add_body = self.append_block("join_add_body");
		let added = self.append_block("join_added");
		self.builder.build_unconditional_branch(add_test)?;
		self.builder.position_at_end(add_test);
		let position = self.load(index)?.int();
		let more = self
			.builder
			.build_int_compare(IntPredicate::SLT, position, length, "")?;
		self.builder
			.build_conditional_branch(more, add_body, added)?;
		self.builder.position_at_end(add_body);
		let at = self.item_pointer(items, task_repr, position)?;
		if task_throws {
			// Replace a cancellation marker with a finished error so that
			// ordering, collection and cleanup use the normal join paths.
			let member = self
				.builder
				.build_load(pointer, at, "")?
				.into_pointer_value();
			let cancelled = self.is_cancelled(member)?;
			let replace = self.append_block("join_cancelled");
			let add = self.append_block("join_member");
			self.builder
				.build_conditional_branch(cancelled, replace, add)?;
			self.builder.position_at_end(replace);
			let raw = self.raw_of_error(self.builtin_error("Cancelled"), task_ret)?;
			let failed = self.finished_block(Some(raw), task_ret, true)?;
			self.builder.build_store(at, failed)?;
			self.builder.build_unconditional_branch(add)?;
			self.builder.position_at_end(add);
		}
		let member = self.builder.build_load(pointer, at, "")?;
		self.call_runtime("fa_join_add", &[join.into(), member.into()])?;
		let next = self
			.builder
			.build_int_add(position, i64.const_int(1, false), "")?;
		self.builder.build_store(index.pointer, next)?;
		self.builder.build_unconditional_branch(add_test)?;
		self.builder.position_at_end(added);

		let raw_type = self.raw_type(ret, throws);
		let result = match raw_type {
			Some(ty) => Some(self.alloca_type(ty, "joined")?),
			None => None,
		};
		let wait = self.append_block("join_next");
		let finished = self.append_block("join_finished");
		let complete = self.append_block("join_complete");
		let done = self.append_block("join_done");
		self.builder.build_unconditional_branch(wait)?;
		self.builder.position_at_end(wait);
		let self_frame = frame.unwrap_or_else(|| pointer.const_null());
		let ended = self
			.runtime_value("fa_join_next", &[join.into(), self_frame.into()])?
			.into_pointer_value();
		let address = self.builder.build_ptr_to_int(ended, self.usize, "")?;
		let none = self.builder.build_int_compare(
			IntPredicate::EQ,
			address,
			self.usize.const_zero(),
			"",
		)?;
		let all = self.builder.build_int_compare(
			IntPredicate::EQ,
			address,
			self.usize.const_int(1, false),
			"",
		)?;
		let suspend = self.append_block("join_wait");
		let one = self.append_block("join_one");
		self.builder.build_conditional_branch(none, suspend, one)?;
		self.builder.position_at_end(suspend);
		if frame.is_some() {
			self.suspend(Some(node), |this| this.emit_drop(tasks))?;
			self.builder.build_unconditional_branch(wait)?;
		} else {
			self.call_noreturn("fa_task_stuck", &[])?;
		}
		self.builder.position_at_end(one);
		self.builder
			.build_conditional_branch(all, complete, finished)?;

		// a task ended
		self.builder.position_at_end(finished);
		let promise_type = self.promise_type(task_ret, task_throws);
		match kind {
			"any" => {
				let raw = self.take_raw(ended, task_ret, task_throws, promise_type)?;
				self.emit_drop(tasks)?;
				if let (Some(slot), Some(raw)) = (result, raw) {
					self.builder.build_store(slot, raw)?;
				}
				self.builder.build_unconditional_branch(done)?;
			}
			"all" if task_throws => {
				let promise = self.promise_of(ended)?;
				let result_field = self
					.builder
					.build_struct_gep(promise_type, promise, 1, "")?;
				let error = if task_ret.has_value() {
					let raw_type = self.raw_type(task_ret, true).expect("a pair");
					let pair = self
						.builder
						.build_load(raw_type, result_field, "")?
						.into_struct_value();
					self.builder
						.build_extract_value(pair, 1, "")?
						.into_pointer_value()
				} else {
					self.builder
						.build_load(pointer, result_field, "")?
						.into_pointer_value()
				};
				let failed = self.builder.build_is_not_null(error, "")?;
				let fail = self.append_block("join_failed");
				self.builder.build_conditional_branch(failed, fail, wait)?;
				self.builder.position_at_end(fail);
				// the error is taken, the other tasks cancelled
				self.clear_result_flag(promise)?;
				self.emit_drop(tasks)?;
				let raw = self.raw_of_error(error, ret)?;
				if let Some(slot) = result {
					self.builder.build_store(slot, raw)?;
				}
				self.builder.build_unconditional_branch(done)?;
			}
			_ => {
				self.builder.build_unconditional_branch(wait)?;
			}
		}

		// every task ended
		self.builder.position_at_end(complete);
		match kind {
			"any" => {
				self.emit_drop(tasks)?;
				if throws && let Some(slot) = result {
					let raw = self.raw_of_error(self.builtin_error("Cancelled"), ret)?;
					self.builder.build_store(slot, raw)?;
					self.builder.build_unconditional_branch(done)?;
				} else {
					self.builder.build_unreachable()?;
				}
			}
			_ => {
				let Repr::Array(result_item) = ret else {
					return Err(self.unsupported(node.index(), "this combinator"));
				};
				let result_item_repr = self.item_repr(result_item, node)?;
				let results = self.new_array(result_item_repr, length, length)?;
				self.builder.build_store(index.pointer, i64.const_zero())?;
				let test = self.append_block("join_collect");
				let body = self.append_block("join_collect_body");
				let collected = self.append_block("join_collected");
				self.builder.build_unconditional_branch(test)?;
				self.builder.position_at_end(test);
				let position = self.load(index)?.int();
				let more =
					self.builder
						.build_int_compare(IntPredicate::SLT, position, length, "")?;
				self.builder
					.build_conditional_branch(more, body, collected)?;
				self.builder.position_at_end(body);
				let at = self.item_pointer(items, task_repr, position)?;
				let member = self
					.builder
					.build_load(pointer, at, "")?
					.into_pointer_value();
				let raw = self.take_raw(member, task_ret, task_throws, promise_type)?;
				let (items_out, _) = self.array_parts(results)?;
				let out = self.item_pointer(items_out, result_item_repr, position)?;
				if kind == "settled" {
					self.store_settled(raw, layout, result_item_repr, out, node)?;
				} else if let Some(raw) = raw {
					let value = if task_throws && task_ret.has_value() {
						self.builder
							.build_extract_value(raw.into_struct_value(), 0, "")?
					} else {
						raw
					};
					if task_ret.has_value() {
						self.builder.build_store(out, value)?;
					}
				}
				let next = self
					.builder
					.build_int_add(position, i64.const_int(1, false), "")?;
				self.builder.build_store(index.pointer, next)?;
				self.builder.build_unconditional_branch(test)?;
				self.builder.position_at_end(collected);
				self.emit_drop(tasks)?;
				let value = Val::new(ret, results);
				let raw = self.raw_of_value(value, ret, throws)?;
				if let (Some(slot), Some(raw)) = (result, raw) {
					self.builder.build_store(slot, raw)?;
				}
				self.builder.build_unconditional_branch(done)?;
			}
		}
		self.builder.position_at_end(done);
		Ok(match (result, raw_type) {
			(Some(slot), Some(ty)) => Some(self.builder.build_load(ty, slot, "")?),
			_ => None,
		})
	}

	/// Moves the raw result out of a done task (it stays, to be dropped).
	fn take_raw(
		&mut self,
		frame: PointerValue<'ctx>,
		ret: Repr,
		throws: bool,
		promise_type: StructType<'ctx>,
	) -> Result<Option<BasicValueEnum<'ctx>>, Error> {
		let _ = promise_type;
		let promise = self.promise_of(frame)?;
		let raw = self.load_promise_raw(promise, ret, throws)?;
		self.clear_result_flag(promise)?;
		Ok(raw)
	}

	/// An outcome of `Task.settled`: the value or the error, as a `T | E`.
	fn store_settled(
		&mut self,
		raw: Option<BasicValueEnum<'ctx>>,
		(result, ret, throws): (TypeId, Repr, bool),
		item_repr: Repr,
		out: PointerValue<'ctx>,
		node: NodeId,
	) -> Result<(), Error> {
		let value_of = |this: &mut Self,
		                value: Option<BasicValueEnum<'ctx>>|
		 -> Result<Option<BasicValueEnum<'ctx>>, Error> {
			// moved out of the task (`take_raw`): owned, no copy
			let value = match value {
				Some(value) => this.fresh(Val::new(ret, value)),
				None if item_repr == Repr::Union => {
					return Ok(Some(this.constant_box(this.type_id(result)).into()));
				}
				None => return Ok(Some(super::zero_of(this.llvm_type(item_repr)))),
			};
			let value = this.box_widened(value, item_repr, Some(result), false, node)?;
			let converted = this.convert(value, item_repr, node.index())?;
			// the array owns it
			let converted = this.take(converted, None)?;
			Ok(converted.value)
		};
		if !throws {
			if let Some(value) = value_of(self, raw)? {
				self.builder.build_store(out, value)?;
			}
			return Ok(());
		}
		let raw = raw.expect("a result");
		let (value, error) = if ret.has_value() {
			let pair = raw.into_struct_value();
			(
				Some(self.builder.build_extract_value(pair, 0, "")?),
				self.builder
					.build_extract_value(pair, 1, "")?
					.into_pointer_value(),
			)
		} else {
			(None, raw.into_pointer_value())
		};
		let failed = self.builder.build_is_not_null(error, "")?;
		let fail = self.append_block("settled_error");
		let succeed = self.append_block("settled_value");
		let after = self.append_block("settled");
		self.builder
			.build_conditional_branch(failed, fail, succeed)?;
		self.builder.position_at_end(fail);
		self.builder.build_store(out, error)?;
		self.builder.build_unconditional_branch(after)?;
		self.builder.position_at_end(succeed);
		if let Some(value) = value_of(self, value)? {
			self.builder.build_store(out, value)?;
		}
		self.builder.build_unconditional_branch(after)?;
		self.builder.position_at_end(after);
		Ok(())
	}
}

// ── workers (N3: design/async.md §3.4, A9, A10) ──────────────────────────

/// Where a worker's state is in its block (`WORKER_STATE` of the runtime).
const WORKER_STATE: u64 = 256;

impl<'ctx> Lowering<'_, 'ctx> {
	/// Whether a type is a worker's handle in an asynchronous program (a
	/// block of the runtime: `Repr::Sync`, its thread, its state).
	fn is_threaded_worker(&self, ty: TypeId) -> bool {
		self.tasks.asynchronous
			&& matches!(
				self.types().kind(ty),
				TypeKind::Sync(fa_analyzer::types::SyncKind::Worker, _)
			)
	}

	/// `MathWorker { … }` in an asynchronous program: the state is built,
	/// moved into a new worker's block, and its thread started. `None` for
	/// another literal.
	pub(crate) fn worker_literal(&mut self, node: NodeId) -> Result<Option<Val<'ctx>>, Error> {
		let ty = self.type_of(node);
		if !self.is_threaded_worker(ty) || self.tasks.worker_state == Some(node) {
			return Ok(None);
		}
		let TypeKind::Sync(_, state_type) = self.types().kind(ty) else {
			return Ok(None);
		};
		let previous = self.tasks.worker_state.replace(node);
		let state = self.object_literal(node);
		self.tasks.worker_state = previous;
		let state = state?;
		if state.repr == Repr::Never {
			return Ok(Some(state));
		}
		let repr = self.repr_of(state_type, node.index())?;
		let state = self.owned_as(state, repr, Some(node))?;
		let size = self.size_of_repr(repr)?;
		let drop = self.drop_at_function(repr, WORKER_STATE)?;
		let block = self
			.runtime_value("fa_worker_new", &[size.into(), drop.into()])?
			.into_pointer_value();
		let at = self.byte_offset(block, WORKER_STATE)?;
		if let Some(raw) = state.value {
			self.builder.build_store(at, raw)?;
		}
		self.call_runtime("fa_worker_start", &[block.into()])?;
		Ok(Some(self.fresh(Val::new(Repr::Sync(ty), block))))
	}

	/// `worker.stop()`: in an asynchronous program, the worker's thread
	/// ends (its handle is consumed; its block goes with its scope).
	pub(crate) fn stop_worker(&mut self, node: NodeId) -> Result<Val<'ctx>, Error> {
		if !self.tasks.asynchronous {
			return Ok(Val::void());
		}
		let worker = self.receiver(node)?;
		if worker.repr == Repr::Never {
			return Ok(worker);
		}
		let Repr::Sync(_) = worker.repr else {
			return Ok(Val::void());
		};
		self.call_runtime("fa_worker_stop", &[worker.value.expect("a worker").into()])?;
		Ok(Val::void())
	}

	/// A call of a method of a worker, in an asynchronous program: a message
	/// to its thread (the arguments copied), whose frame is the task of the
	/// call. Awaited, the caller waits for it; started, it is the task; a
	/// blocking call waits on the worker. `None` for another call.
	pub(crate) fn worker_call(
		&mut self,
		node: NodeId,
		function: &Function<'ctx>,
		info: &CallInfo,
	) -> Result<Option<Val<'ctx>>, Error> {
		if !self.tasks.asynchronous
			|| !matches!(info.arguments.first(), Some(Argument::Receiver(_)))
		{
			return Ok(None);
		}
		let View::Call { callee, .. } = self.view(node) else {
			return Ok(None);
		};
		let target = match self.view(self.ungrouped(callee)) {
			View::Access { target, .. } | View::OptionalAccess { target, .. } => target,
			_ => return Ok(None),
		};
		if !self.is_threaded_worker(self.without_none(self.type_of(target))) {
			return Ok(None);
		}
		if function.lambda {
			return Err(self.unsupported(node.index(), "this worker method"));
		}
		let mode = self.tasks.call_modes.remove(&node);
		let worker = self.receiver(node)?;
		if worker.repr == Repr::Never {
			return Ok(Some(worker));
		}
		let worker = worker.value.expect("a worker").into_pointer_value();
		// the arguments, copied (the worker's thread owns them)
		let mut fields: Vec<(Option<Repr>, BasicValueEnum<'ctx>)> = Vec::new();
		let mut given: Vec<(usize, NodeId)> = info
			.arguments
			.iter()
			.enumerate()
			.filter_map(|(position, argument)| match argument {
				Argument::Given(value) => Some((position, *value)),
				_ => None,
			})
			.collect();
		given.sort_by_key(|(_, value)| self.tree.spans[value.index()].start);
		let mut evaluated: FxHashMap<usize, Val<'ctx>> = FxHashMap::default();
		for (position, value) in given {
			if function.by_pointer.get(position) == Some(&true)
				&& function.borrowed.get(position) != Some(&true)
			{
				return Err(self.unsupported(value.index(), "a mutated argument of a worker"));
			}
			let lowered = self.expr(value)?;
			if lowered.repr == Repr::Never {
				return Ok(Some(lowered));
			}
			evaluated.insert(position, lowered);
		}
		for (position, ((repr, has_default), argument)) in
			function.params.iter().zip(&info.arguments).enumerate()
		{
			match argument {
				Argument::Receiver(_) => {}
				Argument::Given(value) => {
					let lowered = self.convert(evaluated[&position], *repr, value.index())?;
					let copy = self.emit_copy(lowered)?;
					let raw = copy
						.value
						.unwrap_or_else(|| super::zero_of(self.llvm_type(*repr)));
					fields.push((Some(*repr), raw));
					if *has_default {
						fields.push((None, self.context.bool_type().const_int(1, false).into()));
					}
				}
				Argument::Default if *has_default => {
					fields.push((None, super::zero_of(self.llvm_type(*repr))));
					fields.push((None, self.context.bool_type().const_zero().into()));
				}
				_ => return Err(self.unsupported(node.index(), "these arguments of a worker")),
			}
		}
		let types: Vec<BasicTypeEnum<'ctx>> =
			fields.iter().map(|(_, raw)| raw.get_type()).collect();
		let block_type = self.context.struct_type(&types, false);
		let size = block_type.size_of().expect("a sized block");
		let size = self.builder.build_int_cast(size, self.usize, "")?;
		let size = self
			.builder
			.build_int_add(size, self.usize.const_int(1, false), "")?;
		let arguments = self.allocate(size)?;
		for (index, (_, raw)) in fields.iter().enumerate() {
			let at = self
				.builder
				.build_struct_gep(block_type, arguments, index as u32, "")?;
			self.builder.build_store(at, *raw)?;
		}
		let reprs: Vec<Option<Repr>> = fields.iter().map(|(repr, _)| *repr).collect();
		let drop_arguments = self.worker_drop_arguments(function, block_type, &reprs)?;
		let run = self.worker_run(function, block_type, drop_arguments)?;
		// the frame: a task's layout, its resume and destroy functions the runtime's
		let (ret, throws) = (function.ret, function.throws);
		let promise_type = self.promise_type(ret, throws);
		let frame_size = self.finished_size(promise_type);
		let frame_size = self
			.builder
			.build_int_cast(frame_size, self.context.i64_type(), "")?;
		let frame = self
			.runtime_value("fa_call_new", &[frame_size.into()])?
			.into_pointer_value();
		let (resume, destroy) = self.worker_frame_functions()?;
		let pointer = self.pointer_type();
		self.builder
			.build_store(frame, resume.as_global_value().as_pointer_value())?;
		let destroy_slot = unsafe {
			self.builder.build_in_bounds_gep(
				pointer,
				frame,
				&[self.usize.const_int(1, false)],
				"",
			)?
		};
		self.builder
			.build_store(destroy_slot, destroy.as_global_value().as_pointer_value())?;
		let dispose = self.worker_dispose(ret, throws)?;
		let coroutine = self.in_coroutine();
		let call_mode: u64 = match mode {
			Some(CallMode::Await) if coroutine => 1,
			Some(CallMode::Start { detached, .. }) if self.start_kind() == Some(true) => {
				if detached { 2 } else { 1 }
			}
			_ => 0,
		};
		let i32 = self.context.i32_type();
		self.call_runtime(
			"fa_worker_call",
			&[
				worker.into(),
				frame.into(),
				run.as_global_value().as_pointer_value().into(),
				arguments.into(),
				drop_arguments.as_global_value().as_pointer_value().into(),
				dispose.as_global_value().as_pointer_value().into(),
				i32.const_int(call_mode, false).into(),
			],
		)?;
		match mode {
			Some(CallMode::Start { detached, task, .. }) => {
				if detached {
					// done already when run at once (a blocking start)
					if call_mode == 0 {
						self.build_frame_call(&self.builder, frame, 1)?;
					}
					return Ok(Some(Val::void()));
				}
				Ok(Some(self.fresh(Val::new(Repr::Task(task), frame))))
			}
			_ => {
				if call_mode == 1 {
					self.await_frame(frame, Some(node), false, &[])?;
				}
				let raw = self.take_result(frame, ret, throws)?;
				Ok(Some(self.raw_to_value(raw, ret, throws)?))
			}
		}
	}

	/// The resume and destroy functions of the frames of worker calls
	/// (`fastcc`, as `llvm.coro.resume` and `llvm.coro.destroy` call them):
	/// they call `fa_call_resume` and `fa_call_destroy`.
	fn worker_frame_functions(&self) -> Result<(FunctionValue<'ctx>, FunctionValue<'ctx>), Error> {
		let make = |name: &str, target: &str| -> Result<FunctionValue<'ctx>, Error> {
			if let Some(function) = self.module.get_function(name) {
				return Ok(function);
			}
			let pointer = self.pointer_type();
			let function = self.module.add_function(
				name,
				self.context.void_type().fn_type(&[pointer.into()], false),
				Some(Linkage::Internal),
			);
			function.set_call_conventions(FAST_CALLING_CONVENTION);
			self.runtime.add_attributes(function, &["nounwind"]);
			let builder = self.context.create_builder();
			builder.position_at_end(self.context.append_basic_block(function, "entry"));
			let frame = function.get_nth_param(0).expect("a frame");
			builder.build_call(self.runtime.function(target)?, &[frame.into()], "")?;
			builder.build_return(None)?;
			Ok(function)
		};
		Ok((
			make("fa.worker_call.resume", "fa_call_resume")?,
			make("fa.worker_call.destroy", "fa_call_destroy")?,
		))
	}

	/// `fa.worker.drop_arguments(ptr arguments)`: drops the copied arguments
	/// of a call of `function`, then frees their block.
	fn worker_drop_arguments(
		&self,
		function: &Function<'ctx>,
		block_type: StructType<'ctx>,
		reprs: &[Option<Repr>],
	) -> Result<FunctionValue<'ctx>, Error> {
		let name = format!(
			"fa.worker.drop_arguments.{}",
			function.value.get_name().to_string_lossy()
		);
		if let Some(existing) = self.module.get_function(&name) {
			return Ok(existing);
		}
		let pointer = self.pointer_type();
		let drop = self.module.add_function(
			&name,
			self.context.void_type().fn_type(&[pointer.into()], false),
			Some(Linkage::Internal),
		);
		self.runtime.add_attributes(drop, &["nounwind"]);
		let builder = self.context.create_builder();
		builder.position_at_end(self.context.append_basic_block(drop, "entry"));
		let arguments = drop
			.get_nth_param(0)
			.expect("arguments")
			.into_pointer_value();
		for (index, repr) in reprs.iter().enumerate() {
			let Some(repr) = repr else { continue };
			if !self.needs_drop(*repr) {
				continue;
			}
			let at = builder.build_struct_gep(block_type, arguments, index as u32, "")?;
			let value = builder.build_load(self.llvm_type(*repr), at, "")?;
			self.call_drop(&builder, *repr, value)?;
		}
		let size = block_type.size_of().expect("a sized block");
		let size = builder.build_int_cast(size, self.usize, "")?;
		let size = builder.build_int_add(size, self.usize.const_int(1, false), "")?;
		builder.build_call(
			self.runtime.free()?,
			&[
				arguments.into(),
				size.into(),
				self.usize.const_int(16, false).into(),
			],
			"",
		)?;
		builder.build_return(None)?;
		Ok(drop)
	}

	/// `fa.worker.run(ptr state, ptr arguments, ptr frame)`: calls the
	/// synchronous instance of `function` on the worker's thread, the state
	/// as its receiver, stores its result in the frame's promise, then drops
	/// the arguments.
	fn worker_run(
		&mut self,
		function: &Function<'ctx>,
		block_type: StructType<'ctx>,
		drop_arguments: FunctionValue<'ctx>,
	) -> Result<FunctionValue<'ctx>, Error> {
		let name = format!(
			"fa.worker.run.{}",
			function.value.get_name().to_string_lossy()
		);
		if let Some(existing) = self.module.get_function(&name) {
			return Ok(existing);
		}
		let pointer = self.pointer_type();
		let run = self.module.add_function(
			&name,
			self.context
				.void_type()
				.fn_type(&[pointer.into(), pointer.into(), pointer.into()], false),
			Some(Linkage::Internal),
		);
		let builder = self.context.create_builder();
		builder.position_at_end(self.context.append_basic_block(run, "entry"));
		let state = run.get_nth_param(0).expect("a state").into_pointer_value();
		let arguments = run
			.get_nth_param(1)
			.expect("arguments")
			.into_pointer_value();
		let frame = run.get_nth_param(2).expect("a frame").into_pointer_value();
		let mut values: Vec<BasicMetadataValueEnum<'ctx>> = Vec::new();
		let receiver = function.params.first().map(|(repr, _)| *repr);
		match (function.by_pointer.first(), receiver) {
			(Some(true), _) => values.push(state.into()),
			(_, Some(repr)) => {
				values.push(builder.build_load(self.llvm_type(repr), state, "")?.into());
			}
			_ => return Err(Error::Llvm("a worker method without its receiver".into())),
		}
		for index in 0..block_type.count_fields() {
			let field_type = block_type.get_field_type_at_index(index).expect("a field");
			let at = builder.build_struct_gep(block_type, arguments, index, "")?;
			if field_type.is_struct_type()
				&& function.value.get_type().get_param_types()[values.len()].is_pointer_type()
			{
				values.push(at.into());
			} else {
				values.push(builder.build_load(field_type, at, "")?.into());
			}
		}
		let call = builder.build_call(function.value, &values, "")?;
		call.set_call_convention(FAST_CALLING_CONVENTION);
		{
			let raw = self.to_promise_raw(
				&builder,
				call.try_as_basic_value().basic(),
				function.ret,
				function.throws,
			)?;
			let promise_type = self.promise_type(function.ret, function.throws);
			let promise = unsafe {
				builder.build_in_bounds_gep(
					self.context.i8_type(),
					frame,
					&[self.usize.const_int(TASK_AT, false)],
					"",
				)?
			};
			let result = builder.build_struct_gep(promise_type, promise, 1, "")?;
			builder.build_store(result, raw)?;
		}
		builder.build_call(drop_arguments, &[arguments.into()], "")?;
		builder.build_return(None)?;
		Ok(run)
	}

	/// `fa.worker_call.dispose(ptr frame)` of a result shape: drops the
	/// result of a call when it wasn't taken, then frees the call
	/// (`fa_call_free`). Called by the runtime (the C convention).
	fn worker_dispose(&mut self, ret: Repr, throws: bool) -> Result<FunctionValue<'ctx>, Error> {
		let key = format!(
			"dispose.{ret:?}.{throws}.{:?}",
			self.bindings.borrow().len()
		);
		if let Some(function) = self.tasks.finished.get(&key) {
			return Ok(*function);
		}
		let pointer = self.pointer_type();
		let function = self.module.add_function(
			"fa.worker_call.dispose",
			self.context.void_type().fn_type(&[pointer.into()], false),
			Some(Linkage::Internal),
		);
		self.runtime.add_attributes(function, &["nounwind"]);
		self.tasks.finished.insert(key, function);
		let resume = self.builder.get_insert_block().expect("a block");
		let outer = self.frame.take();
		self.begin_function(
			function,
			Repr::Void,
			outer.as_ref().and_then(|frame| frame.owner),
		);
		let result = (|| -> Result<(), Error> {
			let block = function
				.get_nth_param(0)
				.expect("a block")
				.into_pointer_value();
			let promise_type = self.promise_type(ret, throws);
			let promise = self.promise_of(block)?;
			if self.raw_type(ret, throws).is_some() && (self.needs_drop(ret) || throws) {
				let header = self
					.builder
					.build_struct_gep(promise_type, promise, 0, "")?;
				self.drop_promise_result(header, promise, promise_type, ret, throws)?;
			}
			self.call_runtime("fa_call_free", &[block.into()])?;
			self.builder.build_return(None)?;
			Ok(())
		})();
		let ended = self.end_function();
		self.frame = outer;
		self.builder.position_at_end(resume);
		result?;
		ended?;
		Ok(function)
	}
}

// ── async function values (design/async.md §2.2) ─────────────────────────

impl<'ctx> Lowering<'_, 'ctx> {
	/// The entry of a function value: a direct pointer in synchronous
	/// programs, a constant table `{ sync, async }` in asynchronous ones.
	/// The async entry is null for synchronous functions. The value stays
	/// two words, with one environment shared by both entries.
	/// `thunk` skips a declaration's unused environment and supplies defaults.
	pub(crate) fn async_value_entry(
		&mut self,
		function: &Function<'ctx>,
		sync: PointerValue<'ctx>,
		thunk: bool,
	) -> Result<PointerValue<'ctx>, Error> {
		if !self.tasks.asynchronous {
			return Ok(sync);
		}
		if !self.is_async_function(function) {
			return Ok(self.value_entries(sync, self.pointer_type().const_null()));
		}
		let instance = self.async_instance(function)?;
		let entry = if thunk {
			let name = format!("{}.thunk", instance.get_name().to_string_lossy());
			match self.module.get_function(&name) {
				Some(existing) => existing,
				None => {
					// Match the synchronous value ABI, including its omission
					// of declaration-only default flags. The async target gets
					// those flags reinserted by this thunk too.
					let mut parameters = self.thunk_of(function)?.get_type().get_param_types();
					parameters.push(self.context.i32_type().into());
					let thunk_type = self.pointer_type().fn_type(&parameters, false);
					let thunk =
						self.module
							.add_function(&name, thunk_type, Some(Linkage::Internal));
					thunk.set_call_conventions(FAST_CALLING_CONVENTION);
					self.runtime.add_attributes(thunk, &["nounwind"]);
					let builder = self.context.create_builder();
					builder.position_at_end(self.context.append_basic_block(thunk, "entry"));
					let mut arguments = self.thunk_arguments(&builder, function, thunk)?;
					// a slot that dies with this call: the task copies its value
					// (`initial_suspend`, with the aggregates it only reads)
					if (0..function.params.len()).any(|at| self.thunk_slot(function, at)) {
						let mode = thunk.get_last_param().expect("a mode").into_int_value();
						let views = mode.get_type().const_int(MODE_VIEWS, false);
						*arguments.last_mut().expect("a mode") =
							builder.build_or(mode, views, "")?.into();
					}
					let call = builder.build_call(instance, &arguments, "")?;
					call.set_call_convention(FAST_CALLING_CONVENTION);
					let frame = call.try_as_basic_value().basic().expect("a frame");
					builder.build_return(Some(&frame))?;
					thunk
				}
			}
		} else {
			instance
		};
		Ok(self.value_entries(sync, entry.as_global_value().as_pointer_value()))
	}

	/// Every function value in an asynchronous program has an entry table,
	/// even a synchronous function. Function-table indices on wasm have no
	/// spare tag bit, so testing their parity cannot distinguish code/data.
	pub(super) fn value_entries(
		&self,
		sync: PointerValue<'ctx>,
		asynchronous: PointerValue<'ctx>,
	) -> PointerValue<'ctx> {
		if !self.tasks.asynchronous {
			return sync;
		}
		let pointer = self.pointer_type();
		let ty = self
			.context
			.struct_type(&[pointer.into(), pointer.into()], false);
		let table = self.module.add_global(ty, None, "fa.value_entries");
		table.set_initializer(&ty.const_named_struct(&[sync.into(), asynchronous.into()]));
		table.set_constant(true);
		table.set_linkage(Linkage::Private);
		table.as_pointer_value()
	}

	/// A call through a value of an `async` function type in an asynchronous
	/// program: awaited in an async instance, the async entry runs and the
	/// caller waits for its frame; started, its frame is the
	/// task. Otherwise, and for a value without async entry, the synchronous
	/// entry is called (`None`: the caller does it, its mode kept).
	#[allow(clippy::too_many_arguments)]
	pub(crate) fn async_value_call(
		&mut self,
		closure: Val<'ctx>,
		ty: TypeId,
		arguments: &[Val<'ctx>],
		places: &[Option<PointerValue<'ctx>>],
		write_backs: &[WriteBack<'ctx>],
		nodes: &[NodeId],
		node: NodeId,
	) -> Result<Option<Val<'ctx>>, Error> {
		if !self.tasks.asynchronous {
			return Ok(None);
		}
		if !self.is_async_function_type(ty)
			&& !(self.is_started_call(node)
				&& write_backs
					.iter()
					.any(|entry| matches!(entry, WriteBack::TaskView { .. })))
		{
			return Ok(None);
		}
		let (mut params, ret, throws) = self.value_signature(ty, node)?;
		if let Some(arity) = self.declared_arity(node) {
			params.truncate(arity);
		}
		let pair = closure.value.expect("a function value").into_struct_value();
		let entry = self
			.builder
			.build_extract_value(pair, 0, "")?
			.into_pointer_value();
		let environment = self.builder.build_extract_value(pair, 1, "")?;
		let detached = self.is_detached_start(node);
		let mut owned = Vec::new();
		let mut lowered: Vec<BasicMetadataValueEnum<'ctx>> = vec![environment.into()];
		for (position, (repr, argument)) in params.iter().zip(arguments).enumerate() {
			let at = nodes.get(position).copied().unwrap_or(node);
			if !detached && self.borrows_parameter(*repr) {
				let pointer = match places.get(position).copied().flatten() {
					Some(pointer) => pointer,
					None => {
						let argument = self.convert(*argument, *repr, at.index())?;
						let slot = self.alloca(*repr, "argument")?;
						self.builder
							.build_store(slot.pointer, argument.value.expect("an argument"))?;
						slot.pointer
					}
				};
				lowered.push(pointer.into());
				continue;
			}
			let argument =
				self.function_value_argument(ty, position, *argument, *repr, at, detached)?;
			if detached && !self.types().owns_parameter(ty, position) {
				let value = self.take(argument, None)?;
				owned.push(value);
				lowered.push(if self.borrows_parameter(*repr) {
					self.given_place(value)?.into()
				} else {
					value.value.expect("an argument").into()
				});
			} else {
				self.lend_converted(node, argument);
				lowered.push(argument.value.expect("an argument").into());
			}
		}
		let mode = self.tasks.call_modes.remove(&node);
		let pointer = self.pointer_type();
		let table = entry;
		let entry = self.load_entry(table, 0)?;
		let asynchronous = self.load_entry(table, 1)?;
		let has_async = self
			.builder
			.build_is_not_null(asynchronous, "has_async_entry")?;
		let sync_type = self.indirect_type(&params, ret, throws);
		let mut async_params = sync_type.get_param_types();
		async_params.push(self.context.i32_type().into());
		let async_type = pointer.fn_type(&async_params, false);
		let with_async = self.append_block("async_entry");
		let without = self.append_block("sync_entry");
		let merged = self.append_block("entry_called");
		let coroutine = self.in_coroutine();
		match mode {
			Some(CallMode::Await) if coroutine => {
				let raw_type = self.raw_type(ret, throws);
				let slot = match raw_type {
					Some(raw_type) => Some(self.alloca_type(raw_type, "result")?),
					None => None,
				};
				self.builder
					.build_conditional_branch(has_async, with_async, without)?;
				self.builder.position_at_end(with_async);
				let function = self.load_entry(table, 1)?;
				let mut arguments = lowered.clone();
				arguments.push(self.context.i32_type().const_zero().into());
				let call = self
					.builder
					.build_indirect_call(async_type, function, &arguments, "task")?;
				call.set_call_convention(FAST_CALLING_CONVENTION);
				let frame = call
					.try_as_basic_value()
					.basic()
					.expect("a frame")
					.into_pointer_value();
				self.await_frame(frame, Some(node), false, write_backs)?;
				let raw = self.take_result(frame, ret, throws)?;
				if let (Some(slot), Some(raw)) = (slot, raw) {
					self.builder.build_store(slot, raw)?;
				}
				self.builder.build_unconditional_branch(merged)?;
				self.builder.position_at_end(without);
				let call = self
					.builder
					.build_indirect_call(sync_type, entry, &lowered, "")?;
				call.set_call_convention(FAST_CALLING_CONVENTION);
				if let (Some(slot), Some(raw)) = (slot, call.try_as_basic_value().basic()) {
					self.builder.build_store(slot, raw)?;
				}
				self.builder.build_unconditional_branch(merged)?;
				self.builder.position_at_end(merged);
				let raw = match (slot, raw_type) {
					(Some(slot), Some(raw_type)) => {
						Some(self.builder.build_load(raw_type, slot, "")?)
					}
					_ => None,
				};
				self.write_backs(write_backs, raw, throws)?;
				Ok(Some(self.call_result(raw, ret, throws)?))
			}
			Some(CallMode::Start {
				detached,
				task,
				immediate,
			}) => {
				let slot = self.alloca_type(pointer.into(), "task")?;
				let has_async = match self.start_kind() {
					Some(true) => has_async,
					Some(false) => self.context.bool_type().const_zero(),
					None => {
						let lazy = self
							.builder
							.build_not(self.blocking_depth_is_positive()?, "")?;
						self.builder.build_and(has_async, lazy, "")?
					}
				};
				self.builder
					.build_conditional_branch(has_async, with_async, without)?;
				self.builder.position_at_end(with_async);
				let function = self.load_entry(table, 1)?;
				let mut arguments = lowered.clone();
				let mode = if immediate {
					MODE_TASK
				} else {
					self.started_mode(node, detached)
				};
				arguments.push(self.context.i32_type().const_int(mode, false).into());
				let call = self
					.builder
					.build_indirect_call(async_type, function, &arguments, "task")?;
				call.set_call_convention(FAST_CALLING_CONVENTION);
				let frame = call
					.try_as_basic_value()
					.basic()
					.expect("a frame")
					.into_pointer_value();
				if !immediate {
					self.spawn_task(frame, detached)?;
				}
				self.builder.build_store(slot, frame)?;
				self.builder.build_unconditional_branch(merged)?;
				self.builder.position_at_end(without);
				let call = self
					.builder
					.build_indirect_call(sync_type, entry, &lowered, "")?;
				call.set_call_convention(FAST_CALLING_CONVENTION);
				let raw = call.try_as_basic_value().basic();
				if detached {
					self.finish_detached(raw, ret, throws, &owned)?;
					self.builder.build_unconditional_branch(merged)?;
					self.builder.position_at_end(merged);
					return Ok(Some(Val::void()));
				}
				let block = self.finished_block(raw, ret, throws)?;
				self.builder.build_store(slot, block)?;
				self.builder.build_unconditional_branch(merged)?;
				self.builder.position_at_end(merged);
				let frame = self.builder.build_load(pointer, slot, "")?;
				self.write_backs(write_backs, Some(frame), false)?;
				Ok(Some(self.fresh(Val::new(Repr::Task(task), frame))))
			}
			_ => {
				// a blocking call: the synchronous entry (start runs it at once)
				if let Some(mode) = mode {
					self.tasks.call_modes.insert(node, mode);
				}
				let slot = self.alloca_type(pointer.into(), "entry")?;
				self.builder.build_store(slot, entry)?;
				self.builder
					.build_conditional_branch(has_async, with_async, without)?;
				self.builder.position_at_end(with_async);
				let function = self.load_entry(table, 0)?;
				self.builder.build_store(slot, function)?;
				self.builder.build_unconditional_branch(merged)?;
				self.builder.position_at_end(without);
				self.builder.build_unconditional_branch(merged)?;
				self.builder.position_at_end(merged);
				let function = self
					.builder
					.build_load(pointer, slot, "")?
					.into_pointer_value();
				let call = self
					.builder
					.build_indirect_call(sync_type, function, &lowered, "")?;
				call.set_call_convention(FAST_CALLING_CONVENTION);
				self.write_backs(write_backs, call.try_as_basic_value().basic(), throws)?;
				Ok(Some(self.call_result(
					call.try_as_basic_value().basic(),
					ret,
					throws,
				)?))
			}
		}
	}

	/// An entry of the table of an async function value.
	fn load_entry(
		&self,
		table: PointerValue<'ctx>,
		index: u64,
	) -> Result<PointerValue<'ctx>, Error> {
		let pointer = self.pointer_type();
		let at = unsafe {
			self.builder.build_in_bounds_gep(
				pointer,
				table,
				&[self.usize.const_int(index, false)],
				"",
			)?
		};
		Ok(self
			.builder
			.build_load(pointer, at, "")?
			.into_pointer_value())
	}
}

// ── worker pools (`WorkerPool(T)`, `design/decisions.md`) ──────────────────

/// Where a pool's copy of the state is in its block (`POOL_STATE`).
const POOL_STATE: u64 = 384;

impl<'ctx> Lowering<'_, 'ctx> {
	/// `WorkerPool(T) { count, state, timeout }`: a pool block holding a copy
	/// of the state (given, or `T {}` recorded on the literal's type), then
	/// its workers, each made from a copy of it.
	pub(crate) fn worker_pool_literal(
		&mut self,
		node: NodeId,
		info: &fa_analyzer::analysis::ObjectInfo,
	) -> Result<Val<'ctx>, Error> {
		let TypeKind::Sync(_, state_type) = self.types().kind(info.ty) else {
			return Err(self.unsupported(node.index(), "this pool"));
		};
		let mut given: FxHashMap<String, NodeId> = FxHashMap::default();
		for &(name, value) in &info.fields {
			if let fa_analyzer::analysis::FieldValue::Given(value) = value {
				given.insert(self.types().syms.resolve(name).to_string(), value);
			}
		}
		let i64 = self.context.i64_type();
		let integer = |this: &mut Self, name: &str| -> Result<Option<IntValue<'ctx>>, Error> {
			match given.get(name) {
				Some(&value) => {
					let lowered = this.expr(value)?;
					if lowered.repr == Repr::Never {
						return Ok(None);
					}
					Ok(Some(
						this.convert(lowered, Repr::Int(IntRepr::I64), value.index())?
							.int(),
					))
				}
				None => Ok(Some(i64.const_zero())),
			}
		};
		let Some(count) = integer(self, "count")? else {
			return Ok(Val::never());
		};
		let Some(timeout) = integer(self, "timeout")? else {
			return Ok(Val::never());
		};
		let Some(max_queue) = integer(self, "maxQueueSize")? else {
			return Ok(Val::never());
		};
		let state = match given.get("state") {
			Some(&value) => self.expr(value)?,
			None => {
				let View::TypedObject { target, .. } = self.view(node) else {
					return Err(self.unsupported(node.index(), "this pool"));
				};
				self.object_literal(target)?
			}
		};
		if state.repr == Repr::Never {
			return Ok(state);
		}
		let repr = self.repr_of(state_type, node.index())?;
		let state = self.owned_as(state, repr, Some(node))?;
		let size = self.size_of_repr(repr)?;
		let drop = self.drop_at_function(repr, POOL_STATE)?;
		let spawn = self.pool_spawn_function(repr)?;
		let pool = self
			.runtime_value(
				"fa_workers_new",
				&[
					count.into(),
					timeout.into(),
					max_queue.into(),
					size.into(),
					drop.into(),
					spawn.as_global_value().as_pointer_value().into(),
				],
			)?
			.into_pointer_value();
		let at = self.byte_offset(pool, POOL_STATE)?;
		if let Some(raw) = state.value {
			self.builder.build_store(at, raw)?;
		}
		self.call_runtime("fa_workers_fill", &[pool.into()])?;
		Ok(self.fresh(Val::new(Repr::Sync(info.ty), pool)))
	}

	/// `fa.pool.spawn(ptr pool) -> ptr`: a new worker whose state is a copy
	/// of the pool's, its thread started.
	fn pool_spawn_function(&self, repr: Repr) -> Result<FunctionValue<'ctx>, Error> {
		let name = format!("fa.pool.spawn.{repr:?}");
		if let Some(existing) = self.module.get_function(&name) {
			return Ok(existing);
		}
		let pointer = self.pointer_type();
		let spawn = self.module.add_function(
			&name,
			pointer.fn_type(&[pointer.into()], false),
			Some(Linkage::Internal),
		);
		let builder = self.context.create_builder();
		builder.position_at_end(self.context.append_basic_block(spawn, "entry"));
		let pool = spawn.get_nth_param(0).expect("a pool").into_pointer_value();
		let i8 = self.context.i8_type();
		let i64 = self.context.i64_type();
		let from = unsafe {
			builder.build_in_bounds_gep(i8, pool, &[i64.const_int(POOL_STATE, false)], "")?
		};
		let state = builder.build_load(self.llvm_type(repr), from, "")?;
		let copy = self.call_copy(&builder, repr, state)?;
		let size =
			inkwell::types::BasicType::size_of(&self.llvm_type(repr)).expect("a sized state");
		let size = builder.build_int_cast(size, i64, "")?;
		let drop = self.drop_at_function(repr, WORKER_STATE)?;
		let worker = builder
			.build_call(
				self.runtime.function("fa_worker_new")?,
				&[size.into(), drop.into()],
				"",
			)?
			.try_as_basic_value()
			.basic()
			.expect("a worker")
			.into_pointer_value();
		let to = unsafe {
			builder.build_in_bounds_gep(i8, worker, &[i64.const_int(WORKER_STATE, false)], "")?
		};
		builder.build_store(to, copy)?;
		builder.build_call(
			self.runtime.function("fa_worker_start_in_pool")?,
			&[worker.into(), pool.into()],
			"",
		)?;
		builder.build_return(Some(&worker))?;
		Ok(spawn)
	}

	/// `pool.submit(work)`: a job queued in the pool, which a worker's thread
	/// takes and runs (the work called with the worker); its frame is the
	/// task. Only ready work may reserve a place in the queue. An awaiting
	/// coroutine suspends for room. A blocking call waits on its thread.
	pub(crate) fn pool_submit(
		&mut self,
		node: NodeId,
		info: &CallInfo,
		awaited: bool,
	) -> Result<Val<'ctx>, Error> {
		let Some(work) = info.arguments.iter().find_map(|argument| match argument {
			Argument::Given(value) => Some(*value),
			_ => None,
		}) else {
			return Err(self.unsupported(node.index(), "this `submit`"));
		};
		let pool = self.receiver(node)?;
		if pool.repr == Repr::Never {
			return Ok(pool);
		}
		// Keep the receiver and work on the cleanup stack through the wait.
		// Evaluating the work can itself submit to this pool or leave the call.
		let pool = self.own(pool, None)?;
		let pool = pool.value.expect("a pool").into_pointer_value();
		let closure = self.expr(work)?;
		if closure.repr == Repr::Never {
			return Ok(closure);
		}
		let closure = self.own(closure, Some(work))?;
		// a place in the queue, given back when the call takes a worker
		if awaited && self.in_coroutine() {
			let handle = self.coroutine().expect("a coroutine").handle;
			let wait = self.words(WAIT_WORDS, "room")?;
			let status = self
				.runtime_value(
					"fa_workers_reserve",
					&[pool.into(), wait.into(), handle.into()],
				)?
				.into_int_value();
			let ready = self.builder.build_int_compare(
				IntPredicate::EQ,
				status,
				self.context.i32_type().const_int(AWAIT_READY, false),
				"",
			)?;
			let full = self.append_block("queue_full");
			let room = self.append_block("queue_room");
			self.builder.build_conditional_branch(ready, room, full)?;
			self.builder.position_at_end(full);
			self.suspend(Some(node), |this| {
				this.call_runtime("fa_workers_unreserve", &[pool.into(), wait.into()])
			})?;
			self.builder.build_unconditional_branch(room)?;
			self.builder.position_at_end(room);
		} else {
			self.call_runtime("fa_workers_reserve_now", &[pool.into()])?;
		}
		let task = self.type_of(node);
		let (_, ret, throws) = self.task_layout(task, node)?;
		let work_type = self.type_of(work);
		// the job: a frame laid out like a task's, and room for its result
		let promise_type = self.promise_type(ret, throws);
		let frame_size = self.finished_size(promise_type);
		let i64 = self.context.i64_type();
		let frame_size = self.builder.build_int_cast(frame_size, i64, "")?;
		let raw_size = {
			let raw_type = self.promise_raw_type(ret);
			let size = inkwell::types::BasicType::size_of(&raw_type).expect("a sized result");
			self.builder.build_int_cast(size, i64, "")?
		};
		let frame = self
			.runtime_value("fa_job_new", &[frame_size.into(), raw_size.into()])?
			.into_pointer_value();
		let pointer = self.pointer_type();
		let (resume, destroy) = self.job_frame_functions()?;
		self.builder
			.build_store(frame, resume.as_global_value().as_pointer_value())?;
		let destroy_slot = unsafe {
			self.builder.build_in_bounds_gep(
				pointer,
				frame,
				&[self.usize.const_int(1, false)],
				"",
			)?
		};
		self.builder
			.build_store(destroy_slot, destroy.as_global_value().as_pointer_value())?;
		// the closure, owned by the job
		self.unregister(closure);
		let block = self.allocate(self.usize.const_int(16, false))?;
		self.builder
			.build_store(block, closure.value.expect("a function"))?;
		let (run, drop_closure) = self.job_run_functions(node, work_type, ret, throws)?;
		let dispose = self.worker_dispose(ret, throws)?;
		let (timeout_error, drop_result) = self.job_result_functions(ret, throws)?;
		let global = |function: FunctionValue<'ctx>| -> BasicMetadataValueEnum<'ctx> {
			function.as_global_value().as_pointer_value().into()
		};
		self.call_runtime(
			"fa_workers_enqueue",
			&[
				pool.into(),
				frame.into(),
				global(run),
				block.into(),
				global(drop_closure),
				global(dispose),
				global(timeout_error),
				global(drop_result),
			],
		)?;
		Ok(self.fresh(Val::new(Repr::Task(task), frame)))
	}

	/// The resume and destroy functions of the frames of jobs (`fastcc`):
	/// they call `fa_job_resume` and `fa_job_destroy`.
	fn job_frame_functions(&self) -> Result<(FunctionValue<'ctx>, FunctionValue<'ctx>), Error> {
		let make = |name: &str, target: &str| -> Result<FunctionValue<'ctx>, Error> {
			if let Some(function) = self.module.get_function(name) {
				return Ok(function);
			}
			let pointer = self.pointer_type();
			let function = self.module.add_function(
				name,
				self.context.void_type().fn_type(&[pointer.into()], false),
				Some(Linkage::Internal),
			);
			function.set_call_conventions(FAST_CALLING_CONVENTION);
			self.runtime.add_attributes(function, &["nounwind"]);
			let builder = self.context.create_builder();
			builder.position_at_end(self.context.append_basic_block(function, "entry"));
			let frame = function.get_nth_param(0).expect("a frame");
			builder.build_call(self.runtime.function(target)?, &[frame.into()], "")?;
			builder.build_return(None)?;
			Ok(function)
		};
		Ok((
			make("fa.job.resume", "fa_job_resume")?,
			make("fa.job.destroy", "fa_job_destroy")?,
		))
	}

	/// `fa.job.run(ptr worker, ptr closure, ptr result)`: on the worker's
	/// thread, calls the submitted function (its synchronous entry) with the
	/// worker, writes the task's raw result, then drops the closure; and
	/// `fa.job.drop_closure(ptr closure)` (a job cancelled while queued).
	fn job_run_functions(
		&mut self,
		node: NodeId,
		work_type: TypeId,
		ret: Repr,
		throws: bool,
	) -> Result<(FunctionValue<'ctx>, FunctionValue<'ctx>), Error> {
		let pointer = self.pointer_type();
		let (params, work_ret, work_throws) = self.value_signature(work_type, node)?;
		let sync_type = self.indirect_type(&params, work_ret, work_throws);
		let closure_repr = Repr::Function(work_type);
		let closure_type = self.closure_type();
		// drops the closure and frees its block
		let drop_closure = self.module.add_function(
			"fa.job.drop_closure",
			self.context.void_type().fn_type(&[pointer.into()], false),
			Some(Linkage::Internal),
		);
		{
			let builder = self.context.create_builder();
			builder.position_at_end(self.context.append_basic_block(drop_closure, "entry"));
			let block = drop_closure
				.get_nth_param(0)
				.expect("a closure")
				.into_pointer_value();
			let closure = builder.build_load(closure_type, block, "")?;
			self.call_drop(&builder, closure_repr, closure)?;
			builder.build_call(
				self.runtime.free()?,
				&[
					block.into(),
					self.usize.const_int(16, false).into(),
					self.usize.const_int(16, false).into(),
				],
				"",
			)?;
			builder.build_return(None)?;
		}
		let run = self.module.add_function(
			"fa.job.run",
			self.context
				.void_type()
				.fn_type(&[pointer.into(), pointer.into(), pointer.into()], false),
			Some(Linkage::Internal),
		);
		let builder = self.context.create_builder();
		let entry_block = self.context.append_basic_block(run, "entry");
		builder.position_at_end(entry_block);
		let worker = run.get_nth_param(0).expect("a worker");
		let block = run
			.get_nth_param(1)
			.expect("a closure")
			.into_pointer_value();
		let result = run.get_nth_param(2).expect("a result").into_pointer_value();
		let closure = builder
			.build_load(closure_type, block, "")?
			.into_struct_value();
		let entry = builder
			.build_extract_value(closure, 0, "")?
			.into_pointer_value();
		let environment = builder.build_extract_value(closure, 1, "")?;
		let function = self.synchronous_entry(&builder, entry)?;
		let call = builder.build_indirect_call(
			sync_type,
			function,
			&[environment.into(), worker.into()],
			"",
		)?;
		call.set_call_convention(FAST_CALLING_CONVENTION);
		// the task's raw result, as a promise holds it: the function's, with
		// no error when it can't throw
		let _ = throws;
		let raw = self.to_promise_raw(
			&builder,
			call.try_as_basic_value().basic(),
			ret,
			work_throws,
		)?;
		builder.build_store(result, raw)?;
		builder.build_call(drop_closure, &[block.into()], "")?;
		builder.build_return(None)?;
		Ok((run, drop_closure))
	}

	/// `fa.job.timeout_error(ptr frame)`: writes `WorkerTimeout` as the raw
	/// result of a job's promise; `fa.job.drop_result(ptr result)`: drops a
	/// raw result (a job abandoned). Called by the runtime.
	fn job_result_functions(
		&mut self,
		ret: Repr,
		throws: bool,
	) -> Result<(FunctionValue<'ctx>, FunctionValue<'ctx>), Error> {
		let pointer = self.pointer_type();
		let make = |this: &mut Self,
		            name: &str,
		            body: &dyn Fn(&mut Self, PointerValue<'ctx>) -> Result<(), Error>|
		 -> Result<FunctionValue<'ctx>, Error> {
			let function = this.module.add_function(
				name,
				this.context.void_type().fn_type(&[pointer.into()], false),
				Some(Linkage::Internal),
			);
			let resume = this.builder.get_insert_block().expect("a block");
			let outer = this.frame.take();
			this.begin_function(
				function,
				Repr::Void,
				outer.as_ref().and_then(|frame| frame.owner),
			);
			let parameter = function
				.get_nth_param(0)
				.expect("a pointer")
				.into_pointer_value();
			let result = body(this, parameter).and_then(|()| {
				this.builder.build_return(None)?;
				Ok(())
			});
			let ended = this.end_function();
			this.frame = outer;
			this.builder.position_at_end(resume);
			result?;
			ended?;
			Ok(function)
		};
		let timeout_error = make(self, "fa.job.timeout_error", &|this, frame| {
			// a pool without `timeout` never times out: its tasks can't fail
			if !throws || this.raw_type(ret, throws).is_none() {
				return Ok(());
			}
			let error = this
				.runtime_value("fa_error_worker_timeout", &[])?
				.into_pointer_value();
			let raw = this.raw_of_error(error, ret)?;
			let promise_type = this.promise_type(ret, throws);
			let promise = this.promise_of(frame)?;
			let at = this
				.builder
				.build_struct_gep(promise_type, promise, 1, "")?;
			this.builder.build_store(at, raw)?;
			Ok(())
		})?;
		let drop_result = make(self, "fa.job.drop_result", &|this, result| {
			let raw = this
				.builder
				.build_load(this.promise_raw_type(ret), result, "")?;
			match this.raw_of_promise(raw, ret, throws)? {
				Some(raw) => this.drop_raw(raw, ret, throws),
				None => Ok(()),
			}
		})?;
		Ok((timeout_error, drop_result))
	}

	/// `pool.shutdown()`.
	pub(crate) fn pool_shutdown(&mut self, node: NodeId) -> Result<Val<'ctx>, Error> {
		let pool = self.receiver(node)?;
		if pool.repr == Repr::Never {
			return Ok(pool);
		}
		self.call_runtime("fa_workers_shutdown", &[pool.value.expect("a pool").into()])?;
		Ok(Val::void())
	}
}

/// Whether a parameter is a block a started task copies (`own_block`): a
/// union's box, or a variadic array.
pub(crate) fn holds_block(variadic: bool, repr: Repr) -> bool {
	variadic || matches!(repr, Repr::Union | Repr::Optional(Scalar::Union))
}
