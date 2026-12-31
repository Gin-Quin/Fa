//! Strings: immutable blocks shared by their copies.
//!
//! The bytes are WTF-8: UTF-8, in which a lone surrogate takes three bytes. Two halves that meet
//! are always joined, so equal strings have equal bytes.

use core::cmp::Ordering;
use core::ptr::NonNull;
use core::slice;

use crate::memory::{
	ALIGNMENT, Owners, allocate, fa_release, fa_resize, forget_owner, share, size_with_header,
};
use crate::strings::forget_cursor;
use crate::threads::are_running;

/// What stands before the bytes. A constant of the program has the same form.
#[repr(C)]
pub struct Header {
	owners: Owners,
	bytes: usize,
	/// The length of the string: its UTF-16 code units.
	units: usize,
}

/// A string, as the program stores it. The address is null only in an empty slot.
pub type Text = *mut Header;

/// The bytes of a string.
///
/// # Safety
/// `text` is the string of a live slot, and it stays live for `'a`.
pub(crate) unsafe fn bytes<'a>(text: Text) -> &'a [u8] {
	// SAFETY: a live string has its header, then its bytes.
	unsafe { slice::from_raw_parts(text.add(1).cast(), (*text).bytes) }
}

/// The number of UTF-16 code units of a string.
///
/// # Safety
/// `text` is the string of a live slot.
pub(crate) unsafe fn length(text: Text) -> usize {
	// SAFETY: a live string has its header.
	unsafe { (*text).units }
}

/// Whether each code unit of a string is one byte.
///
/// # Safety
/// `text` is the string of a live slot.
pub(crate) unsafe fn is_ascii(text: Text) -> bool {
	// SAFETY: a live string has its header.
	unsafe { (*text).units == (*text).bytes }
}

/// The size of the block of a string with this many bytes. It leaves some room after the bytes,
/// so that a string made of many small parts seldom moves. The room is a fourth of the block at
/// most, and nothing has to keep its size: the length gives it.
fn block_size(bytes: usize) -> usize {
	let size = size_with_header(size_of::<Header>(), bytes);
	let step = (size.next_power_of_two() / 8).max(ALIGNMENT);
	size.next_multiple_of(step)
}

/// A new string holding these parts, one after the other.
pub(crate) fn join(parts: [&[u8]; 2]) -> Text {
	join_counted(parts, parts.map(units).iter().sum())
}

/// The same for parts whose code units are counted. Two halves that meet are still two of them.
pub(crate) fn join_counted([left, right]: [&[u8]; 2], units: usize) -> Text {
	let halves = surrogate_halves(left, right);
	let joined = halves.map(|(high, low)| encode_pair(high, low));
	let (left, middle, right) = match &joined {
		Some(pair) => (&left[..left.len() - 3], &pair[..], &right[3..]),
		None => (left, &[][..], right),
	};
	let bytes = size_with_header(left.len(), middle.len() + right.len());
	// SAFETY: these are the bytes of the three parts.
	unsafe { write([left, middle, right].into_iter(), bytes, units) }
}

/// A new string holding parts in which no halves meet.
///
/// # Safety
/// The parts have this many bytes together.
pub(crate) unsafe fn write<'a>(
	parts: impl Iterator<Item = &'a [u8]>,
	bytes: usize,
	units: usize,
) -> Text {
	let text: NonNull<Header> = allocate(block_size(bytes)).cast();
	// SAFETY: the block has room for the header, then for the parts.
	unsafe {
		text.write(Header {
			owners: Owners::one(),
			bytes,
			units,
		});
		let mut end = text.add(1).cast::<u8>();
		for part in parts {
			end.copy_from_nonoverlapping(NonNull::from(part).cast(), part.len());
			end = end.add(part.len());
		}
	}
	text.as_ptr()
}

/// The two halves of a character that `left` and `right` hold apart.
fn surrogate_halves(left: &[u8], right: &[u8]) -> Option<(u32, u32)> {
	let high = surrogate(left.last_chunk()?)?;
	let low = surrogate(right.first_chunk()?)?;
	(high < 0xdc00 && low >= 0xdc00).then_some((high, low))
}

/// The surrogate that three bytes hold: `ed`, then a byte from `a0`. No other character starts so.
fn surrogate(bytes: &[u8; 3]) -> Option<u32> {
	let [0xed, middle @ 0xa0..=0xbf, last] = *bytes else {
		return None;
	};
	Some(0xd000 | (u32::from(middle) & 0x3f) << 6 | u32::from(last) & 0x3f)
}

fn encode_pair(high: u32, low: u32) -> [u8; 4] {
	let character = 0x10000 + ((high & 0x3ff) << 10 | low & 0x3ff);
	let mut bytes = [0; 4];
	char::from_u32(character)
		.expect("a pair of surrogates is a character")
		.encode_utf8(&mut bytes);
	bytes
}

/// Each character of up to three bytes is one code unit. One of four bytes is two.
pub(crate) fn units(bytes: &[u8]) -> usize {
	if bytes.is_ascii() {
		return bytes.len();
	}
	(bytes.iter())
		.map(|&byte| usize::from(byte & 0xc0 != 0x80) + usize::from(byte >= 0xf0))
		.sum()
}

/// Order by UTF-16 code unit. The first bytes that differ give it, except between a character of
/// two units, which starts with a surrogate, and one from U+D000 to U+FFFF.
pub(crate) fn order(left: &[u8], right: &[u8]) -> Ordering {
	let Some(position) = left
		.iter()
		.zip(right)
		.position(|(left, right)| left != right)
	else {
		return left.len().cmp(&right.len());
	};
	let (left, right) = (&left[position..], &right[position..]);
	if left[0].min(right[0]) >= 0xed {
		code_units(left).cmp(code_units(right))
	} else {
		left[0].cmp(&right[0])
	}
}

/// The code units of whole characters.
pub(crate) fn code_units(bytes: &[u8]) -> impl Iterator<Item = u16> + '_ {
	let mut bytes = bytes.iter().map(|&byte| u32::from(byte));
	let mut low = None;
	core::iter::from_fn(move || {
		if let Some(low) = low.take() {
			return Some(low);
		}
		let first = bytes.next()?;
		let mut next = |character: u32| character << 6 | (bytes.next().unwrap_or(0) & 0x3f);
		let character = match first {
			0..0x80 => first,
			0x80..0xe0 => next(first & 0x1f),
			0xe0..0xf0 => {
				let start = next(first & 0x0f);
				next(start)
			}
			_ => {
				let start = next(first & 0x07);
				let middle = next(start);
				let character = next(middle) - 0x10000;
				low = Some(0xdc00 | (character & 0x3ff) as u16);
				0xd800 | character >> 10
			}
		};
		Some(character as u16)
	})
}

/// The same string for another slot.
///
/// # Safety
/// `text` is null or the string of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_copy(text: Text) -> Text {
	// SAFETY: the block starts with its owners.
	unsafe { share(text) }
}

/// Forgets the string of one slot, and the block with the last of them.
///
/// # Safety
/// `text` is null or the string of a live slot, which is empty afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_release(text: Text) {
	if text.is_null() {
		return;
	}
	// SAFETY: the block starts with its owners, and the last one gives it.
	unsafe {
		// Another thread can release the block as soon as this one forgets it.
		if are_running() {
			forget_cursor(text);
		}
		if forget_owner(text) {
			forget_cursor(text);
			fa_release(text.cast());
		}
	}
}

/// # Safety
/// Both are strings of live slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_concatenate(left: Text, right: Text) -> Text {
	// SAFETY: the caller lends both strings.
	unsafe { join_counted([bytes(left), bytes(right)], length(left) + length(right)) }
}

/// Adds a string at the end of the one in a slot, in the same block when nothing else shares it.
///
/// # Safety
/// `slot` holds a string, and `right` is the string of a live slot, which can be the same.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_append(slot: *mut Text, right: Text) {
	// SAFETY: the caller lends both strings and the slot. A block with one owner belongs to the
	// slot, and `block_size` tells the room that it has.
	unsafe {
		let left = *slot;
		let units = length(left) + length(right);
		let (old, added) = (bytes(left).len(), bytes(right).len());
		if !(*left).owners.is_one() || surrogate_halves(bytes(left), bytes(right)).is_some() {
			*slot = join_counted([bytes(left), bytes(right)], units);
			fa_text_release(left);
			return;
		}
		let size = block_size(size_with_header(old, added));
		let block: Text = match size == block_size(old) {
			true => left,
			false => {
				forget_cursor(left);
				fa_resize(left.cast(), size).cast()
			}
		};
		let source = if right == left { block } else { right };
		let start: *mut u8 = block.add(1).cast();
		start
			.add(old)
			.copy_from_nonoverlapping(source.add(1).cast(), added);
		(*block).bytes = old + added;
		(*block).units = units;
		*slot = block;
	}
}

/// # Safety
/// Both are strings of live slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_equal(left: Text, right: Text) -> bool {
	// SAFETY: the caller lends both strings.
	left == right || unsafe { bytes(left) == bytes(right) }
}

/// Negative, zero or positive, as `left` comes before, with or after `right`.
///
/// # Safety
/// Both are strings of live slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_order(left: Text, right: Text) -> i32 {
	// SAFETY: the caller lends both strings.
	order(unsafe { bytes(left) }, unsafe { bytes(right) }) as i32
}

#[cfg(test)]
mod tests {
	extern crate std;

	use super::*;
	use std::string::String;
	use std::vec::Vec;

	/// The WTF-8 of any code units.
	fn encode(units: &[u16]) -> Vec<u8> {
		let mut bytes = Vec::new();
		for character in char::decode_utf16(units.iter().copied()) {
			match character {
				Ok(character) => bytes.extend(String::from(character).bytes()),
				Err(half) => {
					let unit = half.unpaired_surrogate();
					bytes.extend([
						0xed,
						0x80 | (unit >> 6 & 0x3f) as u8,
						0x80 | (unit & 0x3f) as u8,
					]);
				}
			}
		}
		bytes
	}

	fn joined(left: &[u16], right: &[u16]) -> (Vec<u8>, usize) {
		let text = join([&encode(left), &encode(right)]);
		// SAFETY: `text` is a new string, released once.
		unsafe {
			let result = (bytes(text).to_vec(), (*text).units);
			fa_text_release(text);
			result
		}
	}

	/// Units on both sides of each boundary of the encoding.
	const UNITS: [u16; 12] = [
		0x00, 0x41, 0x7f, 0x80, 0x7ff, 0x800, 0xd7ff, 0xd800, 0xdbff, 0xdc00, 0xdfff, 0xe000,
	];

	#[test]
	fn joining_keeps_the_code_units() {
		for first in UNITS {
			for second in UNITS {
				for third in UNITS {
					let whole = [first, second, third];
					for split in 0..=3 {
						let (left, right) = whole.split_at(split);
						assert_eq!(
							joined(left, right),
							(encode(&whole), 3),
							"{whole:x?} {split}"
						);
					}
				}
			}
		}
	}

	#[test]
	fn a_string_gives_its_code_units_back() {
		for first in UNITS {
			for second in UNITS {
				let units = [first, second];
				assert_eq!(code_units(&encode(&units)).collect::<Vec<_>>(), units);
			}
		}
	}

	#[test]
	fn the_order_is_that_of_the_code_units() {
		let mut texts = std::vec![std::vec![]];
		for first in UNITS.into_iter().chain([0xffff]) {
			texts.push(std::vec![first]);
			texts.extend(UNITS.map(|second| std::vec![first, second]));
		}
		for left in &texts {
			for right in &texts {
				assert_eq!(
					order(&encode(left), &encode(right)),
					left.cmp(right),
					"{left:x?} {right:x?}"
				);
			}
		}
	}

	#[test]
	fn adding_at_the_end_gives_what_joining_gives() {
		let mut expected = Vec::new();
		let mut slot = join([b"", b""]);
		// SAFETY: the slot holds the string, and each copy is released once.
		unsafe {
			for round in 0..300 {
				let shared = fa_text_copy(slot);
				let part = [UNITS[round % 12], UNITS[round / 12 % 12]];
				let part = join([&encode(&part[..1]), &encode(&part[1..])]);
				let whole = join([bytes(shared), bytes(part)]);
				if round % 3 == 0 {
					// The block then has one owner, and the string can grow in place.
					fa_text_release(shared);
				}
				fa_text_append(&mut slot, part);
				expected.extend([round % 12, round / 12 % 12].map(|unit| UNITS[unit]));
				assert_eq!(bytes(slot), bytes(whole));
				assert_eq!(length(slot), expected.len());
				if round % 3 != 0 {
					assert_eq!(length(shared), expected.len() - 2);
					fa_text_release(shared);
				}
				fa_text_release(part);
				fa_text_release(whole);
			}
			assert_eq!(bytes(slot), encode(&expected));
			let itself = slot;
			fa_text_append(&mut slot, itself);
			assert_eq!(length(slot), 2 * expected.len());
			fa_text_release(slot);
		}
	}

	#[test]
	fn copies_share_one_block() {
		let text = join([b"ab", b"c"]);
		// SAFETY: two slots hold the string, each released once.
		unsafe {
			let copy = fa_text_copy(text);
			assert_eq!(copy, text);
			fa_text_release(text);
			assert_eq!(bytes(copy), b"abc");
			fa_text_release(copy);
			fa_text_release(core::ptr::null_mut());
		}
	}
}
