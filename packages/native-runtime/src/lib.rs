//! The runtime of a native Fa program: what LLVM has no instruction for.
//! `design/native-code.md` specifies it.
//!
//! Generated code calls the `fa_` functions with addresses that it owns. Each function turns
//! them into references or slices at once and leaves the work to safe code.

#![no_std]

extern crate alloc;

pub mod arrays;
pub mod big_integers;
pub mod bytes;
pub mod destructors;
pub mod environments;
pub mod fields;
pub mod files;
pub mod growing_arrays;
pub mod hashes;
pub mod memory;
pub mod numbers;
pub mod observers;
pub mod output;
pub mod pools;
#[cfg(feature = "program")]
mod program;
pub mod recursive;
pub mod sockets;
pub mod stop;
pub mod strings;
pub mod tables;
pub mod tasks;
pub mod text;

use core::cell::UnsafeCell;

/// State of the program. A Fa program has one thread until level 7.
struct Global<T>(UnsafeCell<T>);

// SAFETY: only the thread of the program reaches the runtime.
unsafe impl<T> Sync for Global<T> {}

impl<T> Global<T> {
	const fn new(value: T) -> Self {
		Self(UnsafeCell::new(value))
	}

	/// Lends the state to `change`, which must not reach the same state again.
	fn with<R>(&self, change: impl FnOnce(&mut T) -> R) -> R {
		// SAFETY: one thread, and no function of the runtime calls generated code from here.
		change(unsafe { &mut *self.0.get() })
	}
}
