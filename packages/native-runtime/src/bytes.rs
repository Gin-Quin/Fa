//! Byte sequences and the text that they encode in UTF-8.

use alloc::string::String;
use core::mem::MaybeUninit;
use core::ptr::null_mut;
use core::str;

use crate::arrays::Array;
use crate::output::replace_surrogates;
use crate::text::{Text, bytes, join};

/// Writes the UTF-8 of a string as new bytes. U+FFFD replaces each lone surrogate.
///
/// # Safety
/// `text` is the string of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_encode_utf8(text: Text, target: &mut MaybeUninit<Array>) {
	// SAFETY: the caller lends the string.
	let mut encoded = unsafe { bytes(text) }.to_vec();
	replace_surrogates(&mut encoded);
	target.write(Array::of(&encoded));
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

#[cfg(test)]
mod tests {
	extern crate std;

	use super::*;
	use crate::memory::fa_release;
	use crate::text::fa_text_release;
	use std::vec::Vec;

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
