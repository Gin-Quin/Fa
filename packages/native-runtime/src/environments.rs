//! Environments: what a function value captured, or the contents of a cell. The copies of the
//! function or of the cell share it.

use core::ptr::{NonNull, null_mut};

use crate::Global;
use crate::memory::{Owners, allocate, fa_release, forget_owner, share, size_with_header};

/// Gives back the blocks of the captured values, which stand at this address.
type Release = unsafe extern "C" fn(*mut u8);

/// What stands before these values.
#[repr(C)]
pub struct Environment {
	owners: Owners,
	/// `None` when the captured values have no block.
	release: Option<Release>,
}

/// The environments that lost their last owner and still hold their values, or `None` when no
/// release is running. Each one holds the address of the next one where its owners stood.
///
/// A function can capture another one, and so on: the last release of such a chain waits here
/// instead of using the stack.
static PENDING: Global<Option<*mut Environment>> = Global::new();

/// A new environment with room for the captured values, which the caller writes.
#[unsafe(no_mangle)]
pub extern "C" fn fa_environment_create(
	bytes: usize,
	release: Option<Release>,
) -> *mut Environment {
	let block = allocate(size_with_header(size_of::<Environment>(), bytes));
	let environment: NonNull<Environment> = block.cast();
	let header = Environment {
		owners: Owners::one(),
		release,
	};
	// SAFETY: the new block has room for the header.
	unsafe { environment.write(header) };
	environment.as_ptr()
}

/// The same environment for another function value.
///
/// # Safety
/// `environment` is null or that of a live function value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_environment_copy(environment: *mut Environment) -> *mut Environment {
	// SAFETY: the block starts with its owners.
	unsafe { share(environment) }
}

/// Forgets the environment of one function value, and what it holds with the last of them.
///
/// # Safety
/// `environment` is null or that of a live function value, which is empty afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_environment_release(environment: *mut Environment) {
	// SAFETY: the block starts with its owners. After the last one, only this function, then the
	// list, knows it.
	unsafe {
		if !forget_owner(environment) {
			return;
		}
		if (*environment).release.is_none() {
			return fa_release(environment.cast());
		}
		let first = PENDING.with(|pending| pending.replace(environment));
		(environment.cast::<*mut Environment>()).write(first.unwrap_or(null_mut()));
		if first.is_some() {
			return;
		}
		while let Some(next) = next_pending() {
			if let Some(release) = (*next.as_ptr()).release {
				release(next.add(1).as_ptr().cast());
			}
			fa_release(next.as_ptr().cast());
		}
	}
}

/// Takes the first environment of the list. Without any, the release is over.
///
/// # Safety
/// The list holds live environments, each with the address of the next one.
unsafe fn next_pending() -> Option<NonNull<Environment>> {
	PENDING.with(|pending| {
		let first = pending.and_then(NonNull::new);
		// SAFETY: the caller keeps the list.
		*pending = first.map(|first| unsafe { first.cast().read() });
		first
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Releases the environment that another one captured.
	unsafe extern "C" fn release_captured(value: *mut u8) {
		// SAFETY: the captured value is the address of an environment.
		unsafe { fa_environment_release(value.cast::<*mut Environment>().read()) }
	}

	fn capture(environment: *mut Environment) -> *mut Environment {
		let outer = fa_environment_create(size_of::<*mut Environment>(), Some(release_captured));
		// SAFETY: the new environment has room for one address.
		unsafe { outer.add(1).cast::<*mut Environment>().write(environment) };
		outer
	}

	#[test]
	fn a_long_chain_does_not_use_the_stack() {
		let shared = fa_environment_create(1, None);
		let mut chain = shared;
		for _ in 0..1_000_000 {
			chain = capture(chain);
		}
		// SAFETY: `shared` has a second owner. Each owner releases once.
		unsafe {
			fa_environment_copy(shared);
			fa_environment_release(chain);
			assert!(shared.cast::<isize>().read() == 1);
			fa_environment_release(shared);
			fa_environment_release(null_mut());
		}
	}
}
