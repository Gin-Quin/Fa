//! Arrays and byte sequences: items side by side in one block.
//!
//! The runtime knows only the size of an item. Generated code copies and releases the items.

use core::ptr::null_mut;

use crate::memory::fa_allocate;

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
