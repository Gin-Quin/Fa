//! The ends of a program that are not normal: `design/intermediate-representation.md`, section 3.3.

use core::slice;
use core::sync::atomic::{AtomicI32, Ordering::Relaxed};

use fa_operations::integers::{Integer, Operator};

use crate::output::{self, piece, print, print_digits};

const STOPPED: i32 = 101;
const FAILED_TEST: i32 = 1;
const FAILED_COMPILER: i32 = 70;

/// A text of the program itself.
#[repr(C)]
pub struct Literal {
	start: *const u8,
	length: usize,
}

impl Literal {
	#[cfg(test)]
	pub(crate) fn of(text: &'static str) -> Self {
		Self {
			start: text.as_ptr(),
			length: text.len(),
		}
	}

	pub(crate) fn bytes(&self) -> &[u8] {
		// SAFETY: the generator writes the address of a constant with its length.
		unsafe { slice::from_raw_parts(self.start, self.length) }
	}

	fn print(&self) {
		piece(self.bytes());
	}
}

/// Where the source holds the operation that stops.
#[repr(C)]
pub struct Location {
	file: Literal,
	line: u32,
	column: u32,
}

/// Ends the program with the text under construction, then the place in the source.
fn stop_at(location: &Location, status: i32) -> ! {
	piece(b"\n  at ");
	location.file.print();
	for number in [location.line, location.column] {
		piece(b":");
		print_digits(number.into(), false);
	}
	piece(b"\n");
	be_the_last();
	output::write_pieces_to_errors();
	exit(status)
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_stop(reason: &Literal, location: &Location) -> ! {
	piece(b"stop: ");
	reason.print();
	stop_at(location, STOPPED)
}

/// Ends the program with the condition and the values of an assertion, which it has just printed.
/// A failed test lets the next ones run.
#[unsafe(no_mangle)]
pub extern "C" fn fa_assertion_failed(location: &Location, testing: bool) -> ! {
	stop_at(location, if testing { FAILED_TEST } else { STOPPED })
}

/// Computes the exact result again, for the message.
#[unsafe(no_mangle)]
pub extern "C" fn fa_stop_overflow(
	operator: Operator,
	left: &Integer,
	right: &Integer,
	type_name: &Literal,
	location: &Location,
) -> ! {
	piece(b"stop: integer overflow: ");
	match operator.exact(*left, *right) {
		Ok(result) => print(result),
		Err(beyond) => print(beyond),
	}
	piece(b" doesn't fit in ");
	type_name.print();
	stop_at(location, STOPPED)
}

/// Ends without allocating: there may be no memory, or no stack.
fn stop_with(message: &[u8], status: i32) -> ! {
	be_the_last();
	output::flush_or_forget();
	output::try_write(output::ERRORS, message);
	exit(status)
}

pub(crate) fn out_of_memory() -> ! {
	stop_with(b"stop: out of memory\n", STOPPED)
}

#[cfg_attr(
	not(feature = "program"),
	expect(dead_code, reason = "called by `main`")
)]
pub(crate) fn stack_overflow() -> ! {
	stop_with(b"stop: stack overflow\n", STOPPED)
}

#[cfg_attr(
	not(feature = "program"),
	expect(dead_code, reason = "called by the panic handler")
)]
pub(crate) fn internal_error() -> ! {
	stop_with(
		b"internal error: the native runtime failed\n",
		FAILED_COMPILER,
	)
}

/// A blocking call waits for a task that only another turn could end.
pub(crate) fn blocked_forever() -> ! {
	stop_with(
		b"stop: a blocking call waits for a task that cannot run\n",
		STOPPED,
	)
}

/// Every task waits, and none for the time.
pub(crate) fn nothing_to_run() -> ! {
	stop_with(
		b"stop: every task waits, and nothing can wake one\n",
		STOPPED,
	)
}

/// The pending `watch` blocks never leave the turn that ends.
pub(crate) fn endless_blocks() -> ! {
	stop_with(b"stop: the watch blocks keep running each other\n", STOPPED)
}

/// Lets a single thread end the program. The other ones wait for the end.
fn be_the_last() {
	static LAST: AtomicI32 = AtomicI32::new(0);
	// SAFETY: plain calls of the system.
	unsafe {
		let thread = libc::gettid();
		let last = LAST.compare_exchange(0, thread, Relaxed, Relaxed);
		// A stop can fail in its turn.
		while last.is_err_and(|last| last != thread) {
			libc::pause();
		}
	}
}

fn exit(status: i32) -> ! {
	// SAFETY: ends the process at once.
	unsafe { libc::_exit(status) }
}
