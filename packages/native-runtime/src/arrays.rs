//! Arrays and byte sequences: items side by side in one block.
//!
//! The runtime moves the items as bytes. Generated code copies and releases them.

use core::ptr::null_mut;
use core::slice;

use crate::memory::fa_allocate;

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
	pub(crate) fn of_bytes(bytes: &[u8]) -> Self {
		let items = fa_allocate_items(bytes.len(), 1);
		// SAFETY: the new block has room for the bytes. A null one receives none.
		unsafe { items.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len()) };
		Self {
			items,
			length: bytes.len(),
			capacity: bytes.len(),
		}
	}

	/// The items of a byte sequence.
	///
	/// # Safety
	/// The array holds bytes and stays as it is while they are read.
	pub(crate) unsafe fn bytes(&self) -> &[u8] {
		if self.items.is_null() {
			return &[];
		}
		// SAFETY: a live array has as many items as its length.
		unsafe { slice::from_raw_parts(self.items, self.length) }
	}

	#[cfg(test)]
	pub(crate) fn block(self) -> *mut u8 {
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

/// The size of a block of items, or a stop when no address can reach its end.
fn size_of_items(length: usize, item_size: usize) -> usize {
	match length.checked_mul(item_size) {
		Some(size) if size <= isize::MAX as usize => size,
		_ => crate::stop::out_of_memory(),
	}
}
