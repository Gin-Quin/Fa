//! Byte sequences and the text that they encode in UTF-8.

use alloc::borrow::Cow;
use alloc::string::String;
use core::ffi::{CStr, c_char};
use core::mem::MaybeUninit;
use core::ptr::null_mut;
use core::str;

use crate::arrays::Array;
use crate::memory::fa_allocate;
use crate::output::replace_surrogates;
use crate::text::{Text, bytes, join};

/// Writes the UTF-8 of a string as new bytes. U+FFFD replaces each lone surrogate.
///
/// # Safety
/// `text` is the string of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_encode_utf8(text: Text, target: &mut MaybeUninit<Array>) {
	// SAFETY: the caller lends the string.
	target.write(Array::of(&encoded(unsafe { bytes(text) })));
}

/// The bytes of a string in UTF-8.
pub(crate) fn encoded(text: &[u8]) -> Cow<'_, [u8]> {
	let mut encoded = Cow::from(text);
	if text.contains(&0xed) {
		replace_surrogates(encoded.to_mut());
	}
	encoded
}

/// The text of bytes in UTF-8. Otherwise writes the position of the first byte that is not, and
/// gives null.
///
/// # Safety
/// `data` is a live byte sequence.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_decode_utf8(data: &Array, position: &mut MaybeUninit<usize>) -> Text {
	// SAFETY: the caller lends the bytes.
	let bytes = unsafe { data.as_slice() };
	match str::from_utf8(bytes) {
		Ok(_) => join([bytes, &[]]),
		Err(error) => {
			position.write(error.valid_up_to());
			null_mut()
		}
	}
}

/// The text of bytes, with U+FFFD in place of each part that is not UTF-8.
///
/// # Safety
/// `data` is a live byte sequence.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_decode_utf8_lossy(data: &Array) -> Text {
	// SAFETY: the caller lends the bytes.
	let text = String::from_utf8_lossy(unsafe { data.as_slice() });
	join([text.as_bytes(), &[]])
}

/// The UTF-8 bytes of a string and a zero, for C. The caller releases them.
///
/// # Safety
/// `text` is a live string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_to_c(text: Text) -> *mut u8 {
	// SAFETY: the caller lends the string.
	let encoded = encoded(unsafe { bytes(text) });
	let target = fa_allocate(encoded.len() + 1);
	// SAFETY: the new block has room for the bytes and the zero.
	unsafe {
		target.copy_from_nonoverlapping(encoded.as_ptr(), encoded.len());
		target.add(encoded.len()).write(0);
	}
	target
}

/// A string from the bytes before a zero, as [`fa_decode_utf8_lossy`] reads them.
///
/// # Safety
/// `start` designates readable bytes, up to a zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_from_c(start: *const c_char) -> Text {
	// SAFETY: the caller gives a string of C.
	let text = unsafe { CStr::from_ptr(start) }.to_string_lossy();
	join([text.as_bytes(), &[]])
}

#[cfg(test)]
mod tests {
	extern crate std;

	use alloc::vec::Vec;

	use super::*;
	use crate::memory::fa_release;
	use crate::text::fa_text_release;

	#[test]
	fn encoding_replaces_lone_surrogates() {
		let text = join([b"a\xed\xa0\x80", "é".as_bytes()]);
		let mut target = MaybeUninit::uninit();
		// SAFETY: the string and the array are new, each released once.
		unsafe {
			fa_encode_utf8(text, &mut target);
			fa_text_release(text);
			let array = target.assume_init();
			assert_eq!(array.as_slice::<u8>(), "a\u{fffd}é".as_bytes());
			fa_release(array.block());
		}
	}

	/// The text of the bytes, or the position of the first invalid one, then the lossy text.
	fn decoded(data: &[u8]) -> (Result<Vec<u8>, usize>, Vec<u8>) {
		let array = Array::of(data);
		let mut position = MaybeUninit::uninit();
		// SAFETY: the array and the strings are new, each released once.
		unsafe {
			let strict = fa_decode_utf8(&array, &mut position);
			let lossy = fa_decode_utf8_lossy(&array);
			let result = if strict.is_null() {
				Err(position.assume_init())
			} else {
				Ok(bytes(strict).to_vec())
			};
			let replaced = bytes(lossy).to_vec();
			fa_text_release(strict);
			fa_text_release(lossy);
			fa_release(array.block());
			(result, replaced)
		}
	}

	#[test]
	fn decoding_finds_the_first_invalid_byte() {
		for text in ["", "a", "é😀"] {
			let bytes = text.as_bytes().to_vec();
			assert_eq!(decoded(&bytes), (Ok(bytes.clone()), bytes));
		}
		assert_eq!(decoded(b"a\xf0\x9f"), (Err(1), "a\u{fffd}".into()));
		// The encoding of a surrogate is not UTF-8: three invalid bytes.
		let replaced = "é\u{fffd}\u{fffd}\u{fffd}z".into();
		assert_eq!(decoded(b"\xc3\xa9\xed\xa0\x80z"), (Err(2), replaced));
	}
}
