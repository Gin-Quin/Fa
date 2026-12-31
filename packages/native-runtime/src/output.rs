//! What the program writes: the text under construction, then the two streams.

use alloc::vec::Vec;
use core::ffi::c_int;
use core::fmt::{self, Display, Write};
use core::slice;

use crate::Global;
use crate::locks::Shared;
use crate::text::{Text, bytes, join};

/// The text that the printing functions build, one piece after the other. One for each thread
/// is enough: printing a value runs no code of the program.
static PIECES: Global<Vec<u8>> = Global::new();

/// Standard output waits here, until it is worth a call of the system. It has a fixed size, since
/// the end of a program without memory needs it.
static WAITING: Shared<Waiting> = Shared::new(Waiting {
	bytes: [0; FULL],
	length: 0,
});
const FULL: usize = 8192;

struct Waiting {
	bytes: [u8; FULL],
	length: usize,
}

impl Waiting {
	/// Tells whether the program can still write.
	fn add(&mut self, line: &[u8]) -> bool {
		if line.len() > FULL - self.length && !self.flush() {
			return false;
		}
		let Some(place) = self.bytes[self.length..].get_mut(..line.len()) else {
			return try_write(OUTPUT, line);
		};
		place.copy_from_slice(line);
		self.length += line.len();
		true
	}

	fn flush(&mut self) -> bool {
		let length = core::mem::take(&mut self.length);
		try_write(OUTPUT, &self.bytes[..length])
	}
}

const OUTPUT: i32 = 1;
pub(crate) const ERRORS: i32 = 2;

pub(crate) fn piece(bytes: &[u8]) {
	PIECES.with(|pieces| pieces.extend_from_slice(bytes));
}

pub(crate) fn pieces_length() -> usize {
	PIECES.with(|pieces| pieces.len())
}

/// Takes the end of the text under construction.
pub(crate) fn cut_pieces(position: usize) -> Vec<u8> {
	PIECES.with(|pieces| pieces.split_off(position))
}

/// The text under construction, for what formats itself.
pub(crate) struct Pieces;

impl Write for Pieces {
	fn write_str(&mut self, text: &str) -> fmt::Result {
		piece(text.as_bytes());
		Ok(())
	}
}

pub(crate) fn print(value: impl Display) {
	write!(Pieces, "{value}").expect("text grows");
}

/// Text that the generator wrote in the program, such as the name of a field.
///
/// # Safety
/// `start` is the address of `length` bytes of UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_print_literal(start: *const u8, length: usize) {
	// SAFETY: the caller lends a constant.
	piece(unsafe { slice::from_raw_parts(start, length) });
}

/// # Safety
/// `text` is the string of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_print_text(text: Text) {
	// SAFETY: the caller lends the string.
	piece(unsafe { bytes(text) });
}

/// A string inside another value.
///
/// # Safety
/// `text` is the string of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_print_quoted_text(text: Text) {
	// SAFETY: the caller lends the string.
	print_quoted(unsafe { bytes(text) });
}

/// The escaped characters are ASCII, so the bytes between them are whole characters.
fn print_quoted(bytes: &[u8]) {
	piece(b"\"");
	let mut start = 0;
	for (index, &byte) in bytes.iter().enumerate() {
		if let Some(escaped) = fa_operations::text::escape(byte.into()) {
			piece(&bytes[start..index]);
			piece(escaped.as_bytes());
			start = index + 1;
		}
	}
	piece(&bytes[start..]);
	piece(b"\"");
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_print_integer(value: i64) {
	print_digits(value.unsigned_abs().into(), value < 0);
}

pub(crate) fn print_digits(mut magnitude: u128, negative: bool) {
	let mut digits = [0; 40];
	let mut start = digits.len();
	loop {
		start -= 1;
		digits[start] = b'0' + (magnitude % 10) as u8;
		magnitude /= 10;
		if magnitude == 0 {
			break;
		}
	}
	if negative {
		start -= 1;
		digits[start] = b'-';
	}
	piece(&digits[start..]);
}

/// The text built since the last one, as a string.
#[unsafe(no_mangle)]
pub extern "C" fn fa_printed_text() -> Text {
	PIECES.with(|pieces| {
		let text = join([pieces, &[]]);
		pieces.clear();
		text
	})
}

/// Writes the text built since the last one as a line of standard output or standard error.
#[unsafe(no_mangle)]
pub extern "C" fn fa_write_line(errors: bool) {
	piece(b"\n");
	if errors {
		flush();
		if !write_pieces_to_errors() {
			exit_unwritten();
		}
		return;
	}
	let is_written = PIECES.with(|pieces| {
		replace_surrogates(pieces);
		let is_written = WAITING.with(|waiting| waiting.add(pieces));
		pieces.clear();
		is_written
	});
	if !is_written {
		exit_unwritten();
	}
	if is_terminal() {
		flush();
	}
}

/// Writes the text built since the last one to standard error, after all of standard output.
pub(crate) fn write_pieces_to_errors() -> bool {
	flush_or_forget();
	PIECES.with(|pieces| {
		replace_surrogates(pieces);
		let written = try_write(ERRORS, pieces);
		pieces.clear();
		written
	})
}

/// A lone surrogate has no UTF-8 encoding. Its replacement takes three bytes as well.
pub(crate) fn replace_surrogates(bytes: &mut [u8]) {
	// Most texts have none. This looks at several bytes at once.
	if !bytes.contains(&0xed) {
		return;
	}
	let mut start = 0;
	while let Some(offset) = bytes[start..].iter().position(|&byte| byte == 0xed) {
		start += offset;
		if bytes[start + 1] >= 0xa0 {
			bytes[start..start + 3].copy_from_slice("\u{fffd}".as_bytes());
		}
		start += 3;
	}
}

fn is_terminal() -> bool {
	static ANSWER: Shared<Option<bool>> = Shared::new(None);
	// SAFETY: the question changes nothing.
	ANSWER.with(|answer| *answer.get_or_insert_with(|| unsafe { libc::isatty(OUTPUT) == 1 }))
}

/// Writes what standard output still holds back. A program that can no longer write ends with
/// the status 1.
pub(crate) fn flush() {
	if !flush_or_forget() {
		exit_unwritten();
	}
}

/// Before a call of C, which can write too, or end the process.
#[unsafe(no_mangle)]
pub extern "C" fn fa_flush() {
	if WAITING.with(|waiting| waiting.length > 0) {
		flush();
	}
}

/// The same for a program that already ends with another status.
pub(crate) fn flush_or_forget() -> bool {
	WAITING.with(Waiting::flush)
}

fn exit_unwritten() -> ! {
	// SAFETY: ends the process at once.
	unsafe { libc::_exit(1) }
}

/// Writes every byte, or says that it could not.
pub(crate) fn try_write(stream: i32, mut bytes: &[u8]) -> bool {
	while !bytes.is_empty() {
		// SAFETY: the slice is readable for its length.
		let written = unsafe { libc::write(stream, bytes.as_ptr().cast(), bytes.len()) };
		match usize::try_from(written) {
			Ok(count) if count > 0 => bytes = &bytes[count..],
			Err(_) if error_number() == libc::EINTR => {}
			_ => return false,
		}
	}
	true
}

/// The blocks of this file, which live as long as the program.
#[cfg(feature = "checked")]
pub(crate) fn held_blocks() -> isize {
	PIECES.with(|pieces| isize::from(pieces.capacity() > 0))
}

/// Why the last call of the system failed.
pub(crate) fn error_number() -> c_int {
	// SAFETY: the address of the thread's error number is always readable.
	unsafe { *libc::__errno_location() }
}

/// For a call that says nothing else of its failure.
pub(crate) fn clear_error_number() {
	// SAFETY: the address of the thread's error number is always writable.
	unsafe { *libc::__errno_location() = 0 };
}

#[cfg(test)]
mod tests {
	extern crate std;

	use super::*;

	/// The text under construction is shared, so one test uses it.
	#[test]
	fn pieces_make_a_text() {
		for value in [0, 7, -7, i64::MAX, i64::MIN] {
			fa_print_integer(value);
			let text = fa_printed_text();
			// SAFETY: a new string, read before its release.
			unsafe {
				assert_eq!(bytes(text), std::format!("{value}").as_bytes());
				crate::text::fa_text_release(text);
			}
		}
		print_quoted("a \\ \"é\"\n\r\t\0😀".as_bytes());
		let text = fa_printed_text();
		// SAFETY: a new string, read before its release.
		unsafe {
			let expected = r#""a \\ \"é\"\n\r\t\0😀""#;
			assert_eq!(bytes(text), expected.as_bytes());
			crate::text::fa_text_release(text);
		}
		print_digits(u128::MAX, false);
		print_digits(1 << 127, true);
		let text = fa_printed_text();
		// SAFETY: a new string, read before its release.
		unsafe {
			let expected = std::format!("{}{}", u128::MAX, i128::MIN);
			assert_eq!(bytes(text), expected.as_bytes());
			crate::text::fa_text_release(text);
		}
	}

	#[test]
	fn only_lone_surrogates_are_replaced() {
		let mut bytes = *b"\xed\x9f\xbf|\xed\xa0\x80|\xed\xbf\xbf|\xee\x80\x80";
		replace_surrogates(&mut bytes);
		assert_eq!(bytes, *"\u{d7ff}|\u{fffd}|\u{fffd}|\u{e000}".as_bytes());
	}
}
