//! What one thread has at a time: `design/threads.md`.

use core::cell::{Cell, UnsafeCell};
use core::hint::spin_loop;
use core::ptr::null;
use core::sync::atomic::{AtomicU32, Ordering::*};

use crate::threads::{are_running, number};

/// How many times a thread looks at a place before it sleeps.
const LOOKS: u32 = 1000;

/// Looks for a while whether another thread changed something. That is shorter than a sleep.
pub(crate) fn look(mut has_changed: impl FnMut() -> bool) -> bool {
	(0..LOOKS).any(|_| {
		spin_loop();
		has_changed()
	})
}

/// Sleeps while a place holds this value, until [`wake`]. It can also end for nothing.
pub(crate) fn sleep(place: &AtomicU32, value: u32) {
	let operation = libc::FUTEX_WAIT | libc::FUTEX_PRIVATE_FLAG;
	// SAFETY: the place is readable, and there is no time limit.
	unsafe { libc::syscall(libc::SYS_futex, place, operation, value, null::<u8>()) };
}

/// Wakes a thread that sleeps at a place, which can have ended since.
pub(crate) fn wake(place: *const AtomicU32) {
	let operation = libc::FUTEX_WAKE | libc::FUTEX_PRIVATE_FLAG;
	// SAFETY: the system only compares the address.
	unsafe { libc::syscall(libc::SYS_futex, place, operation, 1) };
}

/// A lock, which costs nothing while a single thread runs. The generator writes one after the
/// contents of each shared value, as two zeros.
#[repr(C)]
pub struct Lock {
	/// Zero, or the number of the thread that has it, shifted by [`HAS_SLEEPERS`].
	state: AtomicU32,
	/// How many times this thread took it. Nothing else uses this number.
	calls: Cell<u32>,
}

// SAFETY: only the thread that has the lock uses `calls`.
unsafe impl Sync for Lock {}

/// The bit that asks the owner to wake a thread.
const HAS_SLEEPERS: u32 = 1;

impl Lock {
	const fn free() -> Self {
		Self {
			state: AtomicU32::new(0),
			calls: Cell::new(0),
		}
	}

	fn take(&self) {
		if !are_running() {
			return;
		}
		let own = number() << 1;
		if self.state.load(Relaxed) & !HAS_SLEEPERS != own {
			let mut own = own;
			while (self.state.compare_exchange(0, own, Acquire, Relaxed)).is_err() {
				if !look(|| self.state.load(Relaxed) == 0) {
					self.wait();
					// Other threads can sleep too.
					own |= HAS_SLEEPERS;
				}
			}
		}
		self.calls.update(|calls| calls + 1);
	}

	/// Sleeps until the owner leaves the lock.
	fn wait(&self) {
		let owner = self.state.load(Relaxed);
		if owner != 0 {
			let waited = owner | HAS_SLEEPERS;
			let known = (self.state).compare_exchange(owner, waited, Relaxed, Relaxed);
			if known.is_ok() {
				sleep(&self.state, waited);
			}
		}
	}

	fn leave(&self) {
		// The other threads can begin after the call that took the lock for free.
		if !are_running() || self.state.load(Relaxed) & !HAS_SLEEPERS != number() << 1 {
			return;
		}
		self.calls.update(|calls| calls - 1);
		if self.calls.get() == 0 && self.state.swap(0, Release) & HAS_SLEEPERS != 0 {
			wake(&self.state);
		}
	}
}

/// State that the threads share. One of them has it at a time.
pub(crate) struct Shared<T> {
	lock: Lock,
	state: UnsafeCell<T>,
}

// SAFETY: the lock gives the state to one thread at a time.
unsafe impl<T> Sync for Shared<T> {}

impl<T> Shared<T> {
	pub const fn new(state: T) -> Self {
		Self {
			lock: Lock::free(),
			state: UnsafeCell::new(state),
		}
	}

	/// Lends the state to `change`, which must not reach the same state again.
	pub fn with<R>(&self, change: impl FnOnce(&mut T) -> R) -> R {
		self.lock.take();
		// SAFETY: a thread that has the lock only asks for it again to end the program.
		let result = change(unsafe { &mut *self.state.get() });
		self.lock.leave();
		result
	}
}

/// Waits until no other thread has these contents, then keeps them until [`fa_leave_contents`].
#[unsafe(no_mangle)]
pub extern "C" fn fa_hold_contents(lock: &Lock) {
	lock.take();
}

/// Ends the last [`fa_hold_contents`] of the thread.
#[unsafe(no_mangle)]
pub extern "C" fn fa_leave_contents(lock: &Lock) {
	lock.leave();
	// The next thread can change a text and leave it in the same block.
	if are_running() {
		crate::strings::forget_any_cursor();
	}
}
