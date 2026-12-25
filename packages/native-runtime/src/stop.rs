//! The ends of a program that are not normal: `design/intermediate-representation.md`, section 3.3.

use core::slice;

use crate::output::{self, piece, print_digits};

const STOPPED: i32 = 101;
const FAILED_COMPILER: i32 = 70;

/// A text of the program itself.
#[repr(C)]
pub struct Literal {
	start: *const u8,
	length: usize,
}

impl Literal {
	fn print(&self) {
		// SAFETY: the generator writes the address of a constant with its length.
		piece(unsafe { slice::from_raw_parts(self.start, self.length) });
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
fn stop_at(location: &Location) -> ! {
	piece(b"\n  at ");
	location.file.print();
	for number in [location.line, location.column] {
		piece(b":");
		print_digits(number.into(), false);
	}
	piece(b"\n");
	output::write_pieces_to_errors();
	exit(STOPPED)
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_stop(reason: &Literal, location: &Location) -> ! {
	piece(b"stop: ");
	reason.print();
	stop_at(location)
}

/// Ends the program with the text that it printed since the last line, such as the values of an
/// assertion.
#[unsafe(no_mangle)]
pub extern "C" fn fa_stop_printed(location: &Location) -> ! {
	stop_at(location)
}

/// The exact result comes in two words, the lower one first.
#[unsafe(no_mangle)]
pub extern "C" fn fa_stop_overflow(
	low: u64,
	high: i64,
	type_name: &Literal,
	location: &Location,
) -> ! {
	let result = i128::from(high) << 64 | i128::from(low);
	piece(b"stop: integer overflow: ");
	print_digits(result.unsigned_abs(), result < 0);
	piece(b" doesn't fit in ");
	type_name.print();
	stop_at(location)
}

/// Ends without allocating: there may be no memory, or no stack.
fn stop_with(message: &[u8], status: i32) -> ! {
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

fn exit(status: i32) -> ! {
	// SAFETY: ends the process at once.
	unsafe { libc::_exit(status) }
}
