//! Arrays and byte sequences: items side by side in one block.
//!
//! The runtime moves the items as bytes. Generated code copies and releases them.

use alloc::vec::Vec;
use core::mem::MaybeUninit;
use core::ptr::null_mut;
use core::slice;

use crate::memory::{fa_allocate, fa_resize};

/// An array, as the program stores it.
#[repr(C)]
pub struct Array {
	/// The first item. Null when the array has no block.
	items: *mut u8,
	length: usize,
	/// The number of items that the block can hold, or zero in a view, which has no block.
	capacity: usize,
}

impl Array {
	/// A new array that owns the bits of some items.
	pub(crate) fn of<T: Copy>(values: &[T]) -> Self {
		Self::collect(values.iter().copied())
	}

	/// A new array that owns as many values as the iterator says that it has.
	pub(crate) fn collect<T>(values: impl ExactSizeIterator<Item = T>) -> Self {
		let length = values.len();
		let items = fa_allocate_items(length, size_of::<T>());
		for (position, value) in values.enumerate() {
			// SAFETY: the new block has room for the values.
			unsafe { items.cast::<T>().add(position).write(value) };
		}
		Self {
			items,
			length,
			capacity: length,
		}
	}

	/// The items, which the array still owns.
	///
	/// # Safety
	/// The array holds items of this type and stays as it is while they are read.
	pub(crate) unsafe fn as_slice<T>(&self) -> &[T] {
		if self.items.is_null() {
			return &[];
		}
		// SAFETY: a live array has as many items as its length.
		unsafe { slice::from_raw_parts(self.items.cast(), self.length) }
	}

	/// The items as bytes, some of which nobody ever wrote.
	///
	/// # Safety
	/// The array is live and its items have this size.
	unsafe fn items(&mut self, item_size: usize) -> &mut [MaybeUninit<u8>] {
		if self.items.is_null() {
			return &mut [];
		}
		// SAFETY: a live array has as many items as its length.
		unsafe { slice::from_raw_parts_mut(self.items.cast(), self.length * item_size) }
	}

	pub(crate) fn block(&self) -> *mut u8 {
		self.items
	}
}

/// A block for `length` items, which hold anything. An empty array has none.
#[unsafe(no_mangle)]
pub extern "C" fn fa_allocate_items(length: usize, item_size: usize) -> *mut u8 {
	match size_of_items(length, item_size) {
		0 => null_mut(),
		size => fa_allocate(size),
	}
}

/// Makes sure that the block has room for `count` more items. A block that grows doubles at least,
/// and the new one has room for `least_capacity` items at least.
///
/// # Safety
/// The array is live, owns its block and its items have this size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_array_reserve(
	array: &mut Array,
	count: usize,
	item_size: usize,
	least_capacity: usize,
) {
	let needed = array.length.saturating_add(count);
	if needed > array.capacity {
		let doubled = array.capacity.saturating_mul(2);
		let capacity = doubled.max(needed).max(least_capacity);
		// SAFETY: the array owns its block.
		array.items = unsafe { fa_resize(array.items, size_of_items(capacity, item_size)) };
		array.capacity = capacity;
	}
}

/// Makes room for one more item at a position and gives its address. The room holds anything.
///
/// # Safety
/// The array is live, its items have this size, and the position is at most its length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_array_open(
	array: &mut Array,
	position: usize,
	item_size: usize,
	least_capacity: usize,
) -> *mut u8 {
	// SAFETY: the caller lends the array.
	unsafe { fa_array_reserve(array, 1, item_size, least_capacity) };
	let after = array.length - position;
	array.length += 1;
	// SAFETY: the block has room for the new length.
	unsafe {
		let room = array.items.add(position * item_size);
		if after > 0 {
			room.add(item_size).copy_from(room, after * item_size);
		}
		room
	}
}

/// Closes the room of an item that was taken out.
///
/// # Safety
/// The array is live and its items have this size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_array_close(array: &mut Array, position: usize, item_size: usize) {
	let start = position * item_size;
	// SAFETY: the caller lends the array.
	unsafe { array.items(item_size) }.copy_within(start + item_size.., start);
	array.length -= 1;
}

/// # Safety
/// The array is live and its items have this size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_array_swap(
	array: &mut Array,
	left: usize,
	right: usize,
	item_size: usize,
) {
	// SAFETY: the caller lends the array.
	swap(unsafe { array.items(item_size) }, left, right, item_size);
}

/// # Safety
/// The array is live and its items have this size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_array_reverse(array: &mut Array, item_size: usize) {
	let length = array.length;
	// SAFETY: the caller lends the array.
	let items = unsafe { array.items(item_size) };
	for position in 0..length / 2 {
		swap(items, position, length - 1 - position, item_size);
	}
}

/// Exchanges two items, which can be the same one.
fn swap(items: &mut [MaybeUninit<u8>], left: usize, right: usize, item_size: usize) {
	let (first, second) = (left.min(right), left.max(right));
	if first < second {
		let (before, after) = items.split_at_mut(second * item_size);
		before[first * item_size..][..item_size].swap_with_slice(&mut after[..item_size]);
	}
}

/// Sorts the items by the order that a generated function gives: negative, zero or positive. Items
/// that come together keep their places.
///
/// # Safety
/// The array is live, its items have this size and `order` accepts the addresses of two of them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_array_sort(
	array: &mut Array,
	item_size: usize,
	order: unsafe extern "C" fn(*const u8, *const u8) -> i32,
) {
	// SAFETY: the caller lends the array.
	let items = unsafe { array.items(item_size) };
	let copies = items.to_vec();
	let mut sorted: Vec<_> = copies.chunks_exact(item_size).collect();
	sorted.sort_by(|left, right| {
		// SAFETY: both are items. The copies stand in one block, aligned as every other.
		unsafe { order(left.as_ptr().cast(), right.as_ptr().cast()) }.cmp(&0)
	});
	for (place, item) in items.chunks_exact_mut(item_size).zip(sorted) {
		place.copy_from_slice(item);
	}
}

/// The size of a block of items, or a stop when no address can reach its end.
pub(crate) fn size_of_items(length: usize, item_size: usize) -> usize {
	match length.checked_mul(item_size) {
		Some(size) if size <= isize::MAX as usize => size,
		_ => crate::stop::out_of_memory(),
	}
}

#[cfg(test)]
mod tests {
	extern crate std;

	use super::*;
	use crate::memory::fa_release;

	const NEW: Array = Array {
		items: null_mut(),
		length: 0,
		capacity: 0,
	};

	fn array(items: &[u32]) -> Array {
		let mut array = NEW;
		for (position, &item) in items.iter().enumerate() {
			// SAFETY: the room receives an item at once.
			unsafe {
				fa_array_open(&mut array, position, 4, 3)
					.cast::<u32>()
					.write(item)
			};
		}
		array
	}

	/// The items of an array, which ends here.
	fn items(array: Array) -> Vec<u32> {
		let items = (0..array.length)
			// SAFETY: every item was written.
			.map(|position| unsafe { array.items.cast::<u32>().add(position).read() })
			.collect();
		// SAFETY: the array owns its block.
		unsafe { fa_release(array.items) };
		items
	}

	/// Changes an array of these items, of four bytes each.
	fn changed(given: &[u32], change: impl FnOnce(&mut Array)) -> Vec<u32> {
		let mut array = array(given);
		change(&mut array);
		items(array)
	}

	#[test]
	fn rooms_open_and_close_at_every_position() {
		for length in 0..10 {
			let given: Vec<_> = (0..length).collect();
			assert_eq!(items(array(&given)), given);
			for position in 0..=length as usize {
				let mut expected = given.clone();
				expected.insert(position, 99);
				let opened = changed(&given, |array| {
					// SAFETY: the room receives an item at once.
					unsafe { fa_array_open(array, position, 4, 1).cast::<u32>().write(99) }
				});
				assert_eq!(opened, expected);
				// SAFETY: the position is that of an item.
				let closed = changed(&expected, |array| unsafe {
					fa_array_close(array, position, 4);
				});
				assert_eq!(closed, given);
			}
		}
	}

	#[test]
	fn a_block_that_grows_has_room_for_all_the_items_and_doubles_at_least() {
		changed(&[1, 2, 3], |array| {
			let mut reserve = |count| {
				// SAFETY: the items take four bytes.
				unsafe { fa_array_reserve(array, count, 4, 1) };
				array.capacity
			};
			assert_eq!([0, 7, 10, 11].map(&mut reserve), [3, 10, 20, 20]);
		});
	}

	#[test]
	fn items_change_places() {
		for length in 0..6 {
			let given: Vec<_> = (0..length).collect();
			let mut expected = given.clone();
			expected.reverse();
			// SAFETY: the items take four bytes.
			let reversed = changed(&given, |array| unsafe { fa_array_reverse(array, 4) });
			assert_eq!(reversed, expected);
			for left in 0..length as usize {
				for right in 0..length as usize {
					let mut expected = given.clone();
					expected.swap(left, right);
					// SAFETY: both positions are those of items.
					let swapped = changed(&given, |array| unsafe {
						fa_array_swap(array, left, right, 4);
					});
					assert_eq!(swapped, expected);
				}
			}
		}
	}

	#[test]
	fn a_sort_keeps_the_places_of_equal_items() {
		/// The order of the tens.
		unsafe extern "C" fn order(left: *const u8, right: *const u8) -> i32 {
			// SAFETY: the sort gives the addresses of two items.
			let [left, right] = [left, right].map(|item| unsafe { item.cast::<u32>().read() / 10 });
			left.cmp(&right) as i32
		}
		let given: Vec<_> = (0..100).map(|item| item * 37 % 100).collect();
		let mut expected = given.clone();
		expected.sort_by_key(|item| item / 10);
		// SAFETY: `order` reads items of four bytes.
		let sorted = changed(&given, |array| unsafe { fa_array_sort(array, 4, order) });
		assert_eq!(sorted, expected);
		// SAFETY: as above, without any item.
		assert_eq!(
			changed(&[], |array| unsafe { fa_array_sort(array, 4, order) }),
			[]
		);
	}

	#[test]
	fn items_without_bytes_are_only_counted() {
		let mut array = NEW;
		// SAFETY: an item without bytes needs no write.
		unsafe {
			for _ in 0..5 {
				fa_array_open(&mut array, 0, 0, 4);
			}
			fa_array_swap(&mut array, 0, 4, 0);
			fa_array_reverse(&mut array, 0);
			fa_array_close(&mut array, 4, 0);
			assert_eq!(array.length, 4);
			fa_release(array.items);
		}
		assert!(fa_allocate_items(0, 8).is_null());
	}
}
