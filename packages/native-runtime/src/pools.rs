//! Pools: items in the segments of a growing array, where a slot can be free.

use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::growing_arrays::Segments;
use crate::recursive::apart;

/// A pool, as the program stores it. A columnar is one whose slots stand in pages: only the address
/// of an item depends on them, so the other functions here receive both.
#[repr(C)]
pub struct Pool<Slots = Segments> {
	/// The address of the blocks, then the number of slots.
	pub(crate) slots: Slots,
	/// Null until an item leaves.
	holes: Option<Box<Holes>>,
}

/// The slots without an item.
#[derive(Clone, Default)]
pub struct Holes {
	/// The one freed last comes last.
	free: Vec<usize>,
	/// A bit for each slot, set when it is free. Every slot after them has an item.
	marks: Vec<u64>,
	/// How many items left each slot. Nothing left those after them.
	departures: Vec<u32>,
}

impl Holes {
	fn holds(&self, slot: usize) -> bool {
		(self.marks.get(slot / 64)).is_some_and(|marks| marks >> (slot % 64) & 1 == 1)
	}
}

impl<Slots> Pool<Slots> {
	#[cfg(test)]
	pub(crate) const fn new(slots: Slots) -> Self {
		Self { slots, holes: None }
	}

	/// The slot freed last, for a new item.
	pub(crate) fn take_free_slot(&mut self) -> Option<usize> {
		let holes = self.holes.as_mut()?;
		let slot = holes.free.pop()?;
		holes.marks[slot / 64] ^= 1 << (slot % 64);
		Some(slot)
	}

	pub(crate) fn forget_free_slots(&mut self) {
		self.holes = None;
	}
}

impl Pool {
	fn size(&self) -> usize {
		self.slots.length() - (self.holes.as_ref()).map_or(0, |holes| holes.free.len())
	}

	fn is_live(&self, slot: usize) -> bool {
		!(self.holes.as_ref()).is_some_and(|holes| holes.holds(slot))
	}

	/// The addresses of the items.
	fn items(&self, item_size: usize) -> Vec<*const u8> {
		let live = (0..self.slots.length()).filter(|slot| self.is_live(*slot));
		live.map(|slot| self.slots.item(slot, item_size)).collect()
	}
}

/// The slot of a new item, which holds anything.
///
/// # Safety
/// The pool is live and its items have this size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_pool_open(pool: &mut Pool, item_size: usize) -> usize {
	pool.take_free_slot().unwrap_or_else(|| {
		let slot = pool.slots.length();
		// SAFETY: the caller lends a live pool, with items of this size.
		unsafe { pool.slots.extend(1, item_size) };
		slot
	})
}

/// Frees the slot of an item that left.
#[unsafe(no_mangle)]
pub extern "C" fn fa_pool_close(pool: &mut Pool, slot: usize) {
	let holes = pool.holes.get_or_insert_default();
	let word = slot / 64;
	if holes.marks.len() <= word {
		holes.marks.resize(word + 1, 0);
	}
	holes.marks[word] |= 1 << (slot % 64);
	holes.free.push(slot);
	if holes.departures.len() <= slot {
		holes.departures.resize(slot + 1, 0);
	}
	holes.departures[slot] = holes.departures[slot].wrapping_add(1);
}

/// How many items have left the slot.
#[unsafe(no_mangle)]
pub extern "C" fn fa_pool_departures(pool: &Pool, slot: usize) -> usize {
	let departures = pool
		.holes
		.as_ref()
		.and_then(|holes| holes.departures.get(slot));
	departures.map_or(0, |count| *count as usize)
}

/// The number of items.
#[unsafe(no_mangle)]
pub extern "C" fn fa_pool_size(pool: &Pool) -> usize {
	pool.size()
}

/// Whether a slot has an item.
#[unsafe(no_mangle)]
pub extern "C" fn fa_pool_is_live(pool: &Pool, slot: usize) -> bool {
	pool.is_live(slot)
}

/// The slot of the item that an address is in. Nothing tells apart items without data, so any one of
/// them does.
#[unsafe(no_mangle)]
pub extern "C" fn fa_pool_slot_of(pool: &Pool, address: *const u8, item_size: usize) -> usize {
	let slot = match item_size {
		0 => (0..pool.slots.length()).find(|slot| pool.is_live(*slot)),
		_ => pool.slots.position(address, item_size),
	};
	slot.unwrap_or_default()
}

/// Makes the same slots free in a copy, which has none.
///
/// # Safety
/// `copy` has as many slots and holds no address of free slots yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_pool_copy_holes(pool: &Pool, copy: &mut Pool) {
	copy.holes.clone_from(&pool.holes);
}

/// Whether each item has an equal one of its own in the other pool. The search starts after the
/// last one found, so pools filled in the same order compare in one pass.
///
/// # Safety
/// The pools are live, their items have these sizes and `equal` accepts an address in each pool.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_pool_equal(
	left: &Pool,
	left_size: usize,
	right: &Pool,
	right_size: usize,
	equal: unsafe extern "C" fn(*const u8, *const u8) -> bool,
) -> bool {
	if left.size() != right.size() {
		return false;
	}
	let mut others = right.items(right_size);
	(left.items(left_size).into_iter().enumerate()).all(|(position, item)| {
		let left = &mut others[position..];
		// SAFETY: both are the addresses of items.
		let is_equal = |other: &*const u8| apart(|| unsafe { equal(item, *other) });
		let found = left.iter().position(is_equal);
		found.is_some_and(|found| {
			left[..=found].rotate_right(1);
			true
		})
	})
}

/// Releases a pool, whose items own nothing.
///
/// # Safety
/// The pool is live and is not used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_pool_release(pool: &mut Pool) {
	pool.forget_free_slots();
	// SAFETY: the caller gives up the pool.
	unsafe { pool.slots.release() };
}

#[cfg(test)]
mod tests {
	extern crate std;

	use super::*;

	const SIZE: usize = size_of::<u32>();

	fn add(pool: &mut Pool, item: u32) -> usize {
		// SAFETY: the items have this size, and the slot is one of the pool.
		unsafe {
			let slot = fa_pool_open(pool, SIZE);
			let place = pool.slots.item(slot, SIZE).cast_mut();
			place.cast::<u32>().write(item);
			slot
		}
	}

	fn pool(items: impl IntoIterator<Item = u32>) -> Pool {
		let mut pool = Pool::new(Segments::new());
		for item in items {
			add(&mut pool, item);
		}
		pool
	}

	fn items(pool: &Pool) -> Vec<u32> {
		let items = pool.items(SIZE).into_iter();
		// SAFETY: these are the addresses of the items.
		items
			.map(|item| unsafe { item.cast::<u32>().read() })
			.collect()
	}

	extern "C" fn equal(left: *const u8, right: *const u8) -> bool {
		// SAFETY: the test compares pools of integers.
		unsafe { left.cast::<u32>().read() == right.cast::<u32>().read() }
	}

	fn are_equal(left: &Pool, right: &Pool) -> bool {
		// SAFETY: as above.
		unsafe { fa_pool_equal(left, SIZE, right, SIZE, equal) }
	}

	#[test]
	fn the_slot_freed_last_is_filled_first() {
		let mut pool = pool(0..200);
		for slot in [3, 150, 70] {
			fa_pool_close(&mut pool, slot);
			assert!(!fa_pool_is_live(&pool, slot));
		}
		assert_eq!(fa_pool_size(&pool), 197);
		assert!(!items(&pool).contains(&150));
		assert_eq!(
			[500, 501, 502, 503].map(|item| add(&mut pool, item)),
			[70, 150, 3, 200]
		);
		assert_eq!((fa_pool_size(&pool), pool.slots.length()), (201, 201));
		assert_eq!(items(&pool)[70], 500);
		for slot in 0..201 {
			let last_byte = pool.slots.item(slot, SIZE).wrapping_add(SIZE - 1);
			assert_eq!(fa_pool_slot_of(&pool, last_byte, SIZE), slot);
		}
		// SAFETY: the pool is not used afterwards.
		unsafe { fa_pool_release(&mut pool) };
	}

	#[test]
	fn equality_counts_the_items_in_any_order() {
		let mut left = pool([1, 2, 2, 3]);
		let mut right = pool([3, 9, 2, 1, 2]);
		assert!(!are_equal(&left, &right));
		fa_pool_close(&mut right, 1);
		assert!(are_equal(&left, &right) && are_equal(&right, &left));
		let mut other = pool([1, 1, 2, 3]);
		assert!(!are_equal(&left, &other) && !are_equal(&other, &left));
		for pool in [&mut left, &mut right, &mut other] {
			// SAFETY: as above.
			unsafe { fa_pool_release(pool) };
		}
	}
}
