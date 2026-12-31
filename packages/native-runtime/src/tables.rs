//! Sets and maps: the addresses of the entries in insertion order, and an index of their hashes.
//!
//! An entry has its own block, so it keeps its address while others come and go. Generated code
//! writes, copies and releases what stands in the blocks.

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use core::mem::{MaybeUninit, replace};

use crate::arrays::{Array, fa_array_close, fa_array_open};
use crate::memory::{fa_allocate, fa_release};
use crate::recursive::apart;

type Entry = *mut u8;

/// A set or a map, as the program stores it.
#[repr(C)]
pub struct Table {
	/// The block of each entry.
	entries: Array,
	/// A table without entries can have none.
	index: Option<Box<Index>>,
}

/// Finds the entries by their hashes.
#[derive(Clone, Default)]
struct Index {
	/// The low bits of the hash of each entry.
	hashes: Vec<u32>,
	/// The positions of the entries, or [`FREE`]. A hash takes the first free slot from the one that
	/// its low bits give. Their number is a power of two, and at most half of them are used.
	///
	/// There is none while a table has [`FEW`] entries at most: a look at each hash is enough.
	slots: Vec<u32>,
}

const FREE: u32 = u32::MAX;
const FEW: usize = 8;

impl Table {
	fn entries(&self) -> &[Entry] {
		// SAFETY: the array holds the addresses of the entries.
		unsafe { self.entries.as_slice() }
	}
}

impl Index {
	/// The slots where a hash can be, in order.
	fn places(&self, hash: u32) -> impl Iterator<Item = usize> + use<> {
		let last = self.slots.len() - 1;
		(0..=last).map(move |step| (hash as usize + step) & last)
	}

	fn find(&self, hash: u32, is_key: impl Fn(usize) -> bool) -> Option<usize> {
		if self.slots.is_empty() {
			let mut hashes = self.hashes.iter().enumerate();
			let found = hashes.find(|&(position, &other)| other == hash && is_key(position));
			return found.map(|(position, _)| position);
		}
		(self.places(hash))
			.map(|place| self.slots[place])
			.take_while(|&position| position != FREE)
			.map(|position| position as usize)
			.find(|&position| self.hashes[position] == hash && is_key(position))
	}

	/// Adds the entry after the last one.
	fn push(&mut self, hash: u32) {
		self.hashes.push(hash);
		let count = self.hashes.len();
		if count > FREE as usize {
			crate::stop::out_of_memory();
		}
		if self.slots.len() >= 2 * count {
			self.insert(count as u32 - 1);
		} else if count > FEW {
			self.slots = vec![FREE; (2 * count).next_power_of_two()];
			(0..count as u32).for_each(|position| self.insert(position));
		}
	}

	fn insert(&mut self, position: u32) {
		let mut places = self.places(self.hashes[position as usize]);
		let free = places.find(|&place| self.slots[place] == FREE);
		self.slots[free.expect("half of the slots are free")] = position;
	}

	/// Forgets an entry. Those after it move down.
	fn remove(&mut self, position: usize) {
		if !self.slots.is_empty() {
			self.empty_slot(position as u32);
		}
		self.hashes.remove(position);
		if position < self.hashes.len() {
			for slot in &mut self.slots {
				let moves = *slot != FREE && *slot > position as u32;
				*slot -= u32::from(moves);
			}
		}
	}

	fn empty_slot(&mut self, position: u32) {
		let mut places = self.places(self.hashes[position as usize]);
		let place = places.find(|&place| self.slots[place] == position);
		let mut place = place.expect("the slot of an entry");
		self.slots[place] = FREE;
		// A search ends at a free slot, so what follows this one takes its place again.
		loop {
			place = (place + 1) & (self.slots.len() - 1);
			match replace(&mut self.slots[place], FREE) {
				FREE => return,
				next => self.insert(next),
			}
		}
	}
}

/// The position of a key, or -1.
///
/// # Safety
/// The table is live. `equal` compares the start of an entry with `key`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_table_find(
	table: &Table,
	key: *const u8,
	hash: u64,
	equal: unsafe extern "C" fn(*const u8, *const u8) -> bool,
) -> isize {
	let entries = table.entries();
	let is_key = |position: usize| {
		// SAFETY: both are keys.
		apart(|| unsafe { equal(entries[position], key) })
	};
	let found = (table.index.as_ref()).and_then(|index| index.find(hash as u32, is_key));
	found.map_or(-1, |position| position as isize)
}

/// Adds an entry with a new key after the others and gives the address of its block, which holds
/// anything.
///
/// # Safety
/// The table is live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_table_push(table: &mut Table, hash: u64, item_size: usize) -> Entry {
	let position = table.entries().len();
	let entry = fa_allocate(item_size);
	// SAFETY: the room receives an address at once.
	unsafe {
		fa_array_open(&mut table.entries, position, size_of::<Entry>(), 4)
			.cast::<Entry>()
			.write(entry);
	}
	(table.index.get_or_insert_default()).push(hash as u32);
	entry
}

/// Gives back the block of an entry that was taken out.
///
/// # Safety
/// The table is live and has this position.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_table_remove(table: &mut Table, position: usize) {
	// SAFETY: the table owns the block and forgets it.
	unsafe {
		fa_release(table.entries()[position]);
		fa_array_close(&mut table.entries, position, size_of::<Entry>());
	}
	(table.index.as_mut().expect("a table with entries")).remove(position);
}

/// A table with the same keys at the same positions. Its blocks hold anything.
///
/// # Safety
/// The source is live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_table_copy(
	source: &Table,
	target: &mut MaybeUninit<Table>,
	item_size: usize,
) {
	let entries = (source.entries().iter()).map(|_| fa_allocate(item_size));
	target.write(Table {
		entries: Array::collect(entries),
		index: source.index.clone(),
	});
}

/// Gives back the blocks of a table whose entries own nothing any more.
///
/// # Safety
/// The table is live, and nothing uses it afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_table_release(table: &mut Table) {
	// SAFETY: the table owns its blocks.
	unsafe {
		for &entry in table.entries() {
			fa_release(entry);
		}
		fa_release(table.entries.block());
	}
	table.index = None;
}

#[cfg(test)]
mod tests {
	extern crate std;

	use super::*;

	/// A set of numbers. The hash is the last digit, so that keys share their places.
	struct Numbers(Table);

	unsafe extern "C" fn equal(left: *const u8, right: *const u8) -> bool {
		// SAFETY: both are numbers.
		unsafe { left.cast::<u32>().read() == right.cast::<u32>().read() }
	}

	impl Numbers {
		fn find(&self, number: u32) -> isize {
			let key = (&raw const number).cast();
			// SAFETY: the entries are numbers.
			unsafe { fa_table_find(&self.0, key, u64::from(number % 10), equal) }
		}

		fn push(&mut self, number: u32) {
			// SAFETY: the block receives a number at once.
			unsafe {
				fa_table_push(&mut self.0, u64::from(number % 10), 4)
					.cast::<u32>()
					.write(number);
			}
		}

		/// Checks every position against the expected numbers.
		fn check(&self, expected: &[u32]) {
			let numbers: Vec<_> = (self.0.entries().iter())
				// SAFETY: the entries are numbers.
				.map(|entry| unsafe { entry.cast::<u32>().read() })
				.collect();
			assert_eq!(numbers, expected);
			for number in 0..200 {
				let position = expected.iter().position(|&other| other == number);
				assert_eq!(
					self.find(number),
					position.map_or(-1, |found| found as isize)
				);
			}
		}

		fn release(mut self) {
			// SAFETY: nothing uses the table afterwards.
			unsafe { fa_table_release(&mut self.0) };
		}
	}

	fn empty() -> Numbers {
		// SAFETY: zeros are an empty table.
		Numbers(unsafe { MaybeUninit::zeroed().assume_init() })
	}

	#[test]
	fn entries_come_and_go() {
		let mut table = empty();
		let mut expected = Vec::new();
		table.check(&expected);
		for step in 0..400_usize {
			let number = (step * 37 % 200) as u32;
			if !expected.is_empty() && step % 5 > 2 {
				let position = match step % 5 {
					3 => expected.len() - 1,
					_ => step * 7 % expected.len(),
				};
				expected.remove(position);
				// SAFETY: the table has this position.
				unsafe { fa_table_remove(&mut table.0, position) };
			} else if table.find(number) < 0 {
				expected.push(number);
				table.push(number);
			}
			table.check(&expected);
		}
		assert!(expected.len() > 50);
		while !expected.is_empty() {
			expected.remove(0);
			// SAFETY: the table has an entry.
			unsafe { fa_table_remove(&mut table.0, 0) };
			table.check(&expected);
		}
		table.release();
	}

	#[test]
	fn an_entry_keeps_its_address() {
		let mut table = empty();
		(0..3).for_each(|number| table.push(number));
		let address = table.0.entries()[1];
		(3..100).for_each(|number| table.push(number));
		// SAFETY: the table has an entry.
		unsafe { fa_table_remove(&mut table.0, 0) };
		assert_eq!(table.0.entries()[0], address);
		table.release();
	}

	#[test]
	fn a_copy_has_its_own_blocks() {
		for count in [0, 1, 4, 5, 60] {
			let mut table = empty();
			(0..count).for_each(|number| table.push(number));
			let mut copy = MaybeUninit::uninit();
			// SAFETY: the blocks of the copy receive numbers at once.
			let mut copy = unsafe {
				fa_table_copy(&table.0, &mut copy, 4);
				let copy = Numbers(copy.assume_init());
				for (number, entry) in (0..count).zip(copy.0.entries()) {
					entry.cast::<u32>().write(number);
				}
				copy
			};
			copy.push(100);
			let mut expected: Vec<_> = (0..count).collect();
			table.check(&expected);
			expected.push(100);
			copy.check(&expected);
			table.release();
			copy.release();
		}
	}
}
