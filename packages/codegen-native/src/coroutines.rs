//! The functions that can wait, as coroutines of LLVM: `design/native-code.md`, section 4.
//!
//! LLVM splits a coroutine into the function that starts it and those that resume or destroy a
//! frame that waits: https://llvm.org/docs/Coroutines.html

use crate::llvm::{BOOLEAN, Label, Machine, Word};
use crate::module::Writer;
use crate::runtime::{self, WORD};

/// The end of a coroutine: it gives its status, frees its frame, then answers its caller. A
/// cancellation enters at the second block and a wait at the last one.
const RETURN: &str = ".return";
const FREE: &str = ".free";
const SUSPENDED: &str = ".suspended";

/// What the text of every coroutine holds.
pub const COROUTINE: &str = "@llvm.coro.id(";

/// The frame of the running coroutine.
pub fn frame() -> Word {
	Word::pointer("%.frame")
}

/// The answer of the call, in a slot that outlives its frame.
fn answer() -> Word {
	Word::pointer("%.answer")
}

/// What a function that waits answers in place of its status. No error has this address.
pub fn waits() -> Word {
	Word::pointer("inttoptr (i64 1 to ptr)")
}

impl Writer<'_, '_> {
	/// Makes a coroutine of the function, before its first instruction. `suspended` is what its
	/// caller receives when it waits.
	pub fn open_coroutine(&mut self, suspended: &Word) {
		self.is_coroutine = true;
		let caller = self.pointer_slot(".caller");
		self.slot_outside_frame(&answer());
		self.emit(format_args!(
			"%.id = call token {COROUTINE}i32 0, {caller}, ptr null, ptr null)"
		));
		let size = self.result(WORD, "call i64 @llvm.coro.size.i64()");
		let block = self.compute(&runtime::ALLOCATE, &[size]);
		self.emit(format_args!(
			"{} = call noalias ptr @llvm.coro.begin(token %.id, {block})",
			frame().name
		));
		self.store(&Word::null(), &caller);
		self.store(suspended, &answer());
	}

	/// Suspends the coroutine, which goes on with the next instruction. A cancellation goes to a
	/// block that leaves the call, then frees its frame.
	pub fn suspend(&mut self, cancelled: &Label) {
		let answer = "call i8 @llvm.coro.suspend(token none, i1 false)";
		let answer = self.result(Machine::Integer(8), answer);
		let resumed = self.label();
		let cases = [(0, resumed.clone()), (1, cancelled.clone())];
		self.switch(&answer, &cases, &Label::named(SUSPENDED));
		self.place(&resumed);
	}

	/// The status of a call from its answer, once it has ended.
	pub fn wait_for(&mut self, answer: &Word, cancelled: &Label) -> Word {
		let status = self.pointer_temporary();
		self.store(answer, &status);
		let [waiting, ended] = [(); 2].map(|()| self.label());
		let waits = format!("icmp eq {answer}, {}", waits().name);
		let waits = self.result(BOOLEAN, waits);
		self.branch(&waits, &waiting, &ended);
		self.place(&waiting);
		self.call(&runtime::TASK_AWAIT, &[frame()]);
		self.suspend(cancelled);
		let late = self.compute(&runtime::TASK_STATUS, &[]);
		self.store(&late, &status);
		self.place(&ended);
		self.load(Machine::Pointer, &status)
	}

	/// Ends the call, once it has left its blocks.
	pub fn return_status(&mut self, status: &Word) {
		self.store(status, &answer());
		self.jump(&Label::named(RETURN));
	}

	/// Ends a cancelled call, once it has left its blocks.
	pub fn free_frame(&mut self) {
		self.jump(&Label::named(FREE));
	}

	/// Writes the end of the coroutine.
	pub fn close_coroutine(&mut self) {
		self.place(&Label::named(RETURN));
		let status = self.load(Machine::Pointer, &answer());
		self.call(&runtime::TASK_RETURN, &[status]);
		self.place(&Label::named(FREE));
		let block = format!("call ptr @llvm.coro.free(token %.id, {})", frame());
		let block = self.result(Machine::Pointer, block);
		self.call(&runtime::RELEASE, &[block]);
		self.place(&Label::named(SUSPENDED));
		self.emit(format_args!(
			"call void @llvm.coro.end({}, i1 false, token none)",
			frame()
		));
		let answer = self.load(Machine::Pointer, &answer());
		self.close(format_args!("ret {answer}"));
	}
}
