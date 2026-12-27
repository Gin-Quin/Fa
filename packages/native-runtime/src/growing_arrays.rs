//! Growing arrays: items in segments that never move, of 8, 8, 16, 32… items.
//!
//! A segment ends with the addresses of all the segments up to itself. The last one so finds every
//! item, and a header that was read before a new segment still finds the items that it shows.

use crate::arrays::size_of_items;
use crate::memory::{fa_allocate, fa_release};

/// A growing array, as the program stores it.
#[repr(C)]
pub struct GrowingArray {
	/// The addresses at the end of the last segment. Null when the array has no segment.
	segments: *mut *mut u8,
	/// Every segment that these items need exists, and no other one.
	length: usize,
	/// The position of the first item, for a view, with the mark of a view.
	start: usize,
}

/// The number of items of a segment.
fn room(segment: usize) -> usize {
	4 << segment.max(1)
}

/// The number of segments that hold this many items.
fn segments(length: usize) -> usize {
	match length.checked_sub(1) {
		None => 0,
		Some(last) => (last | 4).ilog2() as usize - 1,
	}
}

/// Makes room for more items after the last one. The room holds anything.
///
/// # Safety
/// The array is live, owns its segments and its items have this size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_growing_extend(
	array: &mut GrowingArray,
	count: usize,
	item_size: usize,
) {
	let before = segments(array.length);
	array.length += count;
	for segment in before..segments(array.length) {
		let items = size_of_items(room(segment), item_size);
		let block = fa_allocate(items + (segment + 1) * size_of::<*mut u8>());
		// SAFETY: the block has room for the addresses after the items. Eight items take a multiple
		// of eight bytes, so the addresses are aligned. The array owns as many segments as it gives
		// here, and none when it gives null.
		unsafe {
			let segments = block.add(items).cast::<*mut u8>();
			segments.copy_from_nonoverlapping(array.segments, segment);
			segments.add(segment).write(block);
			array.segments = segments;
		}
	}
}

/// Releases the segments of an array, whose items own nothing.
///
/// # Safety
/// The array is live, owns its segments and is not used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_growing_release(array: &GrowingArray) {
	for segment in 0..segments(array.length) {
		// SAFETY: the array owns this many segments. The last one holds the addresses, its own too.
		unsafe { fa_release(array.segments.add(segment).read()) };
	}
}

#[cfg(test)]
mod tests {
	extern crate std;

	use core::ptr::null_mut;
	use std::vec::Vec;

	use super::*;

	#[test]
	fn segments_have_the_decided_sizes() {
		let sizes: Vec<_> = (0..6).map(room).collect();
		assert_eq!(sizes, [8, 8, 16, 32, 64, 128]);
		let mut end = 0;
		for segment in 0..20 {
			assert_eq!(segments(end), segment);
			assert_eq!(segments(end + 1), segment + 1);
			end += room(segment);
		}
	}

	#[test]
	fn items_never_move_and_an_older_header_still_finds_its_own() {
		let mut array = GrowingArray {
			segments: null_mut(),
			length: 0,
			start: 0,
		};
		let mut places = Vec::new();
		let mut headers = Vec::new();
		for step in [0, 1, 6, 1, 1, 20, 300] {
			// SAFETY: the array owns its segments and holds integers of four bytes.
			unsafe { fa_growing_extend(&mut array, step, 4) };
			for position in places.len()..array.length {
				// SAFETY: the array has this item.
				let place = unsafe { item(array.segments, position) };
				// SAFETY: as above.
				unsafe { place.write(position as u32) };
				places.push(place);
			}
			headers.push((array.segments, array.length));
			for &(segments, length) in &headers {
				for (position, &place) in places.iter().enumerate().take(length) {
					// SAFETY: the header shows this item.
					let found = unsafe { item(segments, position) };
					assert_eq!(found, place);
					// SAFETY: as above.
					assert_eq!(unsafe { found.read() }, position as u32);
				}
			}
		}
		// SAFETY: the integers own nothing.
		unsafe { fa_growing_release(&array) };
	}

	/// The place of an item, as generated code finds it.
	///
	/// # Safety
	/// These segments hold the item.
	unsafe fn item(segments: *mut *mut u8, position: usize) -> *mut u32 {
		let level = (position | 4).ilog2();
		let first = (1 << level) & !7;
		// SAFETY: the caller gives a position that the segments hold.
		unsafe {
			let segment = segments.add(level as usize - 2).read();
			segment.cast::<u32>().add(position - first)
		}
	}
}
