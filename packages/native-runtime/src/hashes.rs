//! Hashes: equal keys have equal ones.

use crate::recursive::apart;
use crate::text::{Text, bytes};

/// Joins two hashes in a third one, where every bit counts and their order too.
#[unsafe(no_mangle)]
pub extern "C" fn fa_hash_pair(left: u64, right: u64) -> u64 {
	let [left, right] = [left ^ 0x9e37_79b9_7f4a_7c15, right ^ 0xd1b5_4a32_d192_ed03];
	let product = u128::from(left) * u128::from(right);
	product as u64 ^ (product >> 64) as u64
}

/// # Safety
/// `text` is the string of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_hash_text(text: Text) -> u64 {
	// SAFETY: the caller lends the string. Equal strings have equal bytes.
	let bytes = unsafe { bytes(text) };
	bytes.chunks(8).fold(bytes.len() as u64, |hash, chunk| {
		let mut word = [0; 8];
		word[..chunk.len()].copy_from_slice(chunk);
		fa_hash_pair(hash, u64::from_le_bytes(word))
	})
}

/// The hash of a key by the function of its type. A search in a table needs it even while the
/// program compares or hashes the value that holds the table.
///
/// # Safety
/// `hash` accepts the key.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_hash_key(
	key: *const u8,
	hash: unsafe extern "C" fn(*const u8) -> u64,
) -> u64 {
	// SAFETY: the caller gives the right address.
	apart(|| unsafe { hash(key) })
}

#[cfg(test)]
mod tests {
	extern crate std;

	use std::collections::HashSet;

	use super::*;
	use crate::text::{fa_text_release, join};

	#[test]
	fn the_low_bits_spread_regular_numbers() {
		for shift in [0, 1, 8, 20, 32, 52] {
			let low: HashSet<_> = (0..1024_u64)
				.map(|number| fa_hash_pair(number << shift, 0) % 4096)
				.collect();
			// Random hashes would take 906 places.
			assert!(low.len() > 600, "{} places for shift {shift}", low.len());
		}
	}

	#[test]
	fn a_text_hashes_all_of_its_bytes() {
		let texts = [
			"",
			"\0",
			"\0\0",
			"a",
			"abcdefgh",
			"abcdefgh\0",
			"abcdefghi",
			"bbcdefghi",
		];
		let hashes: HashSet<_> = (texts.iter())
			.map(|text| {
				let text = join([text.as_bytes(), &[]]);
				// SAFETY: the string is new and released once.
				unsafe {
					let hash = fa_hash_text(text);
					fa_text_release(text);
					hash
				}
			})
			.collect();
		assert_eq!(hashes.len(), texts.len());
	}
}
