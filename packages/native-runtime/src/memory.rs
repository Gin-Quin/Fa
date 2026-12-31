//! Blocks of memory. Every allocation of a program goes through here, those of the runtime too.

use alloc::rc::Rc;
use core::alloc::Layout;
use core::ptr::{NonNull, null_mut};
use core::sync::atomic::{AtomicIsize, Ordering::*};

use crate::threads::are_running;

/// The alignment that the C library gives to every block: enough for any Fa value.
pub const ALIGNMENT: usize = 16;

/// A new block of `size` bytes. Stops the program when the system has no memory left.
#[unsafe(no_mangle)]
pub extern "C" fn fa_allocate(size: usize) -> *mut u8 {
	// SAFETY: `malloc` accepts any size, and one byte gives every block its own address.
	new_block(unsafe { libc::malloc(size.max(1)) })
}

/// The same, at a multiple of `alignment`, a power of two of at least the size of an address.
pub(crate) fn allocate_aligned(size: usize, alignment: usize) -> *mut u8 {
	let mut block = null_mut();
	// SAFETY: it writes an address, which stays null without memory. `free` takes it back.
	unsafe { libc::posix_memalign(&mut block, alignment, size) };
	new_block(block)
}

fn new_block(block: *mut libc::c_void) -> *mut u8 {
	if block.is_null() {
		crate::stop::out_of_memory();
	}
	#[cfg(feature = "checked")]
	checked::allocated();
	block.cast()
}

/// Gives a block back. A null address owns nothing.
///
/// # Safety
/// `block` is null or comes from [`fa_allocate`], and nothing uses it afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_release(block: *mut u8) {
	if block.is_null() {
		return;
	}
	crate::strings::forget_cursor(block);
	#[cfg(feature = "checked")]
	checked::released(block);
	// SAFETY: the caller owns the block.
	unsafe { libc::free(block.cast()) };
}

/// Changes the size of a block, which can move it. The bytes up to the smaller size stay.
///
/// # Safety
/// As for [`fa_release`]: the caller uses only the block returned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_resize(block: *mut u8, size: usize) -> *mut u8 {
	if block.is_null() {
		return fa_allocate(size);
	}
	crate::strings::forget_cursor(block);
	// The program has to forget the old address, even when the block could stay there.
	#[cfg(feature = "checked")]
	// SAFETY: the caller owns the block and forgets it.
	let block = unsafe { checked::move_block(block) };
	// SAFETY: the caller owns the block.
	let block = unsafe { libc::realloc(block.cast(), size.max(1)) };
	if block.is_null() {
		crate::stop::out_of_memory();
	}
	block.cast()
}

/// What a block with several owners starts with: their number, or [`Owners::PROGRAM`].
#[repr(transparent)]
pub struct Owners(AtomicIsize);

impl Owners {
	/// A constant of the program, which nobody releases.
	const PROGRAM: isize = -1;

	pub(crate) const fn one() -> Self {
		Self(AtomicIsize::new(1))
	}

	/// Whether nothing else shares the block. Only its owner can then share it again.
	pub(crate) fn is_one(&self) -> bool {
		self.0.load(Acquire) == 1
	}

	/// Changes the number and gives the one before. Threads that share the block can do it at the
	/// same time, which costs more.
	fn add(&self, owners: isize) -> isize {
		if are_running() {
			return self.0.fetch_add(owners, AcqRel);
		}
		let before = self.0.load(Relaxed);
		self.0.store(before + owners, Relaxed);
		before
	}
}

/// One more owner of a block.
///
/// # Safety
/// `block` is null or a live block that starts with its owners.
pub(crate) unsafe fn share<Block>(block: *mut Block) -> *mut Block {
	// SAFETY: the caller lends the block.
	if let Some(owners) = unsafe { block.cast::<Owners>().as_ref() }
		&& owners.0.load(Relaxed) != Owners::PROGRAM
	{
		owners.add(1);
	}
	block
}

/// Forgets one owner of a block, and the block with the last of them.
///
/// # Safety
/// As for [`share`]. The owner does not use the block afterwards.
pub(crate) unsafe fn give_back<Block>(block: *mut Block) {
	// Another thread can release the block of a text as soon as this one forgets it.
	if are_running() {
		crate::strings::forget_cursor(block.cast());
	}
	// SAFETY: the caller lends the block, and the last owner gives it.
	unsafe {
		if forget_owner(block) {
			fa_release(block.cast());
		}
	}
}

/// Forgets one owner of a block. Gives whether it was the last one, which releases the block.
///
/// # Safety
/// As for [`share`].
pub(crate) unsafe fn forget_owner<Block>(block: *mut Block) -> bool {
	// SAFETY: the caller lends the block.
	match unsafe { block.cast::<Owners>().as_ref() } {
		None => false,
		Some(owners) if owners.is_one() => true,
		Some(owners) if owners.0.load(Relaxed) == Owners::PROGRAM => false,
		Some(owners) => owners.add(-1) == 1,
	}
}

/// Another reference to what a handle of the program designates: a task, an observer or a source.
///
/// # Safety
/// `handle` comes from [`Rc::into_raw`] and was not released.
pub(crate) unsafe fn shared<T>(handle: *const T) -> Rc<T> {
	// SAFETY: the handle holds one reference.
	unsafe {
		Rc::increment_strong_count(handle);
		Rc::from_raw(handle)
	}
}

/// The collections of the runtime use the same blocks as the program.
pub struct Blocks;

// SAFETY: the blocks are those of the C library, aligned for every layout accepted here.
unsafe impl core::alloc::GlobalAlloc for Blocks {
	unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
		if layout.align() > ALIGNMENT {
			return null_mut();
		}
		fa_allocate(layout.size())
	}

	unsafe fn dealloc(&self, block: *mut u8, _: Layout) {
		// SAFETY: the collection owns the block.
		unsafe { fa_release(block) }
	}

	unsafe fn realloc(&self, block: *mut u8, _: Layout, size: usize) -> *mut u8 {
		// SAFETY: the collection owns the block.
		unsafe { fa_resize(block, size) }
	}
}

/// The size of a header followed by `length` bytes, or a stop when no address can reach it.
pub(crate) fn size_with_header(header: usize, length: usize) -> usize {
	match header.checked_add(length) {
		Some(size) if size <= isize::MAX as usize => size,
		_ => crate::stop::out_of_memory(),
	}
}

pub(crate) fn allocate(size: usize) -> NonNull<u8> {
	NonNull::new(fa_allocate(size)).expect("a block has an address")
}

#[cfg(feature = "checked")]
pub mod checked {
	//! The tests run each program with this accounting: a forgotten release and a use after a
	//! release both show.

	use core::sync::atomic::{AtomicIsize, Ordering::Relaxed};

	static LIVE: AtomicIsize = AtomicIsize::new(0);

	pub(super) fn allocated() {
		LIVE.fetch_add(1, Relaxed);
	}

	pub(super) fn released(block: *mut u8) {
		LIVE.fetch_sub(1, Relaxed);
		// SAFETY: the block is still allocated, for all of its usable size.
		unsafe {
			let size = libc::malloc_usable_size(block.cast());
			block.write_bytes(0xdd, size);
		}
	}

	/// A copy of a block, which is released.
	pub(super) unsafe fn move_block(block: *mut u8) -> *mut u8 {
		// SAFETY: the block is still allocated, for all of its usable size.
		unsafe {
			let size = libc::malloc_usable_size(block.cast());
			let copy = super::fa_allocate(size);
			copy.copy_from_nonoverlapping(block, size);
			super::fa_release(block);
			copy
		}
	}

	pub fn live_blocks() -> isize {
		LIVE.load(Relaxed)
	}
}
