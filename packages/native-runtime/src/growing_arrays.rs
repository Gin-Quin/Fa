//! Growing arrays: items in segments that never move, of 8, 8, 16, 32… items.
//!
//! A segment ends with the addresses of all the segments up to itself. The last one so finds every
//! item, and a header that was read before a new segment still finds the items that it shows.

use crate::arrays::size_of_items;
use crate::memory::{fa_allocate, fa_release};

/// A growing array, as the program stores it.
#[repr(C)]
pub struct GrowingArray {
	segments: Segments,
	/// The position of the first item, for a view, with the mark of a view.
	start: usize,
}

/// Items that never move.
#[repr(C)]
pub struct Segments {
	/// The addresses at the end of the last segment. Null when there is no segment.
	addresses: *mut *mut u8,
	/// Every segment that these items need exists, and no other one.
	length: usize,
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

impl Segments {
	#[cfg(test)]
	pub(crate) const fn new() -> Self {
		Self {
			addresses: core::ptr::null_mut(),
			length: 0,
		}
	}

	pub(crate) fn length(&self) -> usize {
		self.length
	}

	/// The address of an item, as generated code finds it. The position is less than the length.
	pub(crate) fn item(&self, position: usize, item_size: usize) -> *const u8 {
		debug_assert!(position < self.length);
		let level = (position | 4).ilog2();
		let first = (1 << level) & !7;
		// SAFETY: the segments hold every position before the length.
		unsafe {
			let segment = self.addresses.add(level as usize - 2).read();
			segment.add((position - first) * item_size)
		}
	}

	/// The position of the item that an address is in. The last segments hold most of the items.
	pub(crate) fn position(&self, address: *const u8, item_size: usize) -> Option<usize> {
		(0..segments(self.length)).rev().find_map(|segment| {
			// SAFETY: there are this many segments.
			let start = unsafe { self.addresses.add(segment).read() };
			let inside = (address as usize).checked_sub(start as usize)?;
			let first = if segment == 0 { 0 } else { room(segment) };
			(inside < room(segment) * item_size).then(|| first + inside / item_size)
		})
	}

	/// Makes room for more items after the last one. The room holds anything.
	///
	/// # Safety
	/// The segments are live and the items have this size.
	pub(crate) unsafe fn extend(&mut self, count: usize, item_size: usize) {
		let before = segments(self.length);
		self.length += count;
		for segment in before..segments(self.length) {
			let items = size_of_items(room(segment), item_size);
			let block = fa_allocate(items + (segment + 1) * size_of::<*mut u8>());
			// SAFETY: the block has room for the addresses after the items. Eight items take a
			// multiple of eight bytes, so the addresses are aligned. There are as many segments as
			// it gives here, and none when it gives null.
			unsafe {
				let addresses = block.add(items).cast::<*mut u8>();
				addresses.copy_from_nonoverlapping(self.addresses, segment);
				addresses.add(segment).write(block);
				self.addresses = addresses;
			}
		}
	}

	/// # Safety
	/// The segments are live and are not used afterwards.
	pub(crate) unsafe fn release(&self) {
		for segment in 0..segments(self.length) {
			// SAFETY: there are this many segments. The last one holds the addresses, its own too.
			unsafe { fa_release(self.addresses.add(segment).read()) };
		}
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
	// SAFETY: the caller lends the array.
	unsafe { array.segments.extend(count, item_size) };
}

/// Releases the segments of an array, whose items own nothing.
///
/// # Safety
/// The array is live, owns its segments and is not used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_growing_release(array: &GrowingArray) {
	// SAFETY: the caller gives up the array.
	unsafe { array.segments.release() };
}

#[cfg(test)]
mod tests {
	extern crate std;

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
			segments: Segments::new(),
			start: 0,
		};
		let mut places = Vec::new();
		let mut headers = Vec::new();
		for step in [0, 1, 6, 1, 1, 20, 300] {
			// SAFETY: the array owns its segments and holds integers of four bytes.
			unsafe { fa_growing_extend(&mut array, step, 4) };
			for position in places.len()..array.segments.length {
				let place = item(&array.segments, position);
				// SAFETY: the array has this item.
				unsafe { place.write(position as u32) };
				places.push(place);
			}
			headers.push(Segments { ..array.segments });
			for header in &headers {
				for (position, &place) in places.iter().enumerate().take(header.length) {
					let found = item(header, position);
					assert_eq!(found, place);
					// SAFETY: the header shows this item.
					assert_eq!(unsafe { found.read() }, position as u32);
				}
			}
		}
		// SAFETY: the integers own nothing.
		unsafe { fa_growing_release(&array) };
	}

	fn item(segments: &Segments, position: usize) -> *mut u32 {
		segments.item(position, 4).cast_mut().cast()
	}
}
