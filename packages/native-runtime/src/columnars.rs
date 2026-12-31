//! Columnars: pools whose items stand in pages of a fixed number of slots.
//!
//! The compiler chooses how a page keeps the values of each field together. Here a page only has a
//! size, and an address that is a multiple of its number of slots, a power of two. It ends with its
//! number among those of the columnar.

use core::ptr::null_mut;

use crate::arrays::size_of_items;
use crate::memory::{allocate_aligned, fa_release, fa_resize};
use crate::pools::Pool;

/// The pages of a columnar.
#[repr(C)]
pub struct Pages {
	/// The addresses of the pages, with room for a power of two of them. Null without a page.
	addresses: *mut *mut u8,
	/// Every page that this number of slots needs exists, and no other one.
	slots: usize,
}

impl Pages {
	/// The address of a page.
	///
	/// # Safety
	/// The page exists.
	unsafe fn page(&self, number: usize) -> *mut u8 {
		// SAFETY: the caller names a page that exists.
		unsafe { self.addresses.add(number).read() }
	}

	/// # Safety
	/// The pages are live and have these sizes. There are `number` of them.
	unsafe fn add_page(&mut self, number: usize, page_slots: usize, item_size: usize) {
		if number == 0 || number.is_power_of_two() {
			let room = (number * 2).max(1) * size_of::<*mut u8>();
			// SAFETY: the table is null or a block that belongs to the pages.
			self.addresses = unsafe { fa_resize(self.addresses.cast(), room) }.cast();
		}
		let items = size_of_items(page_slots, item_size);
		let page = allocate_aligned(items + size_of::<usize>(), page_slots);
		// SAFETY: the page has room for its number after the items. They take a multiple of 64 bytes,
		// so the number is aligned. The table has room for one more address.
		unsafe {
			page.add(items).cast::<usize>().write(number);
			self.addresses.add(number).write(page);
		}
	}
}

/// Makes room for more items after the last slot. The room holds anything.
///
/// # Safety
/// The columnar is live, and its pages have this number of slots, a power of two of at least 64,
/// and items of this size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_columnar_extend(
	columnar: &mut Pool<Pages>,
	count: usize,
	page_slots: usize,
	item_size: usize,
) {
	let pages = &mut columnar.slots;
	let before = pages.slots.div_ceil(page_slots);
	pages.slots += count;
	for number in before..pages.slots.div_ceil(page_slots) {
		// SAFETY: the caller lends the columnar, which has the pages before this one.
		unsafe { pages.add_page(number, page_slots, item_size) };
	}
}

/// The slot of a new item, which holds anything.
///
/// # Safety
/// As for [`fa_columnar_extend`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_columnar_open(
	columnar: &mut Pool<Pages>,
	page_slots: usize,
	item_size: usize,
) -> usize {
	columnar.take_free_slot().unwrap_or_else(|| {
		let slot = columnar.slots.slots;
		// SAFETY: the caller lends the columnar.
		unsafe { fa_columnar_extend(columnar, 1, page_slots, item_size) };
		slot
	})
}

/// Releases a columnar, whose items own nothing.
///
/// # Safety
/// The columnar is live, has pages of this number of slots and is not used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_columnar_release(columnar: &mut Pool<Pages>, page_slots: usize) {
	columnar.forget_free_slots();
	let pages = &mut columnar.slots;
	for number in 0..pages.slots.div_ceil(page_slots) {
		// SAFETY: the page exists, and the caller gives up the columnar.
		unsafe { fa_release(pages.page(number)) };
	}
	// SAFETY: as above.
	unsafe { fa_release(pages.addresses.cast()) };
	pages.addresses = null_mut();
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::pools::{fa_pool_close, fa_pool_size};

	const SLOTS: usize = 64;
	const SIZE: usize = 12;

	#[test]
	fn a_page_ends_with_its_number_and_its_address_leaves_room_for_a_slot() {
		let mut columnar = Pool::new(Pages {
			addresses: null_mut(),
			slots: 0,
		});
		for (count, pages) in [(0, 0), (1, 1), (63, 1), (1, 2), (400, 8), (0, 8)] {
			// SAFETY: every call gives the same sizes.
			unsafe { fa_columnar_extend(&mut columnar, count, SLOTS, SIZE) };
			assert_eq!(columnar.slots.slots.div_ceil(SLOTS), pages);
			for number in 0..pages {
				// SAFETY: the page exists.
				unsafe {
					let page = columnar.slots.page(number);
					assert_eq!(page.addr() % SLOTS, 0);
					assert_eq!(page.add(SLOTS * SIZE).cast::<usize>().read(), number);
				}
			}
		}
		// SAFETY: as above. The columnar has the layout of a pool.
		let mut open = || unsafe { fa_columnar_open(&mut columnar, SLOTS, SIZE) };
		assert_eq!([open(), open()], [465, 466]);
		// SAFETY: the function reads nothing but the number of slots and the free ones.
		let pool = unsafe { &mut *(&raw mut columnar).cast::<Pool>() };
		fa_pool_close(pool, 70);
		assert_eq!(fa_pool_size(pool), 466);
		// SAFETY: as above. The columnar is not used after its release.
		unsafe {
			assert_eq!(fa_columnar_open(&mut columnar, SLOTS, SIZE), 70);
			fa_columnar_release(&mut columnar, SLOTS);
		}
	}
}
