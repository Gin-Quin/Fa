//! The stacks of a lane: `design/threads.md`.
//!
//! A blocking call keeps its stack until it can go on. Meanwhile, the lane gives its turns on another
//! one, so the calls that wait can end in any order.

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::mem::MaybeUninit;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use libc::ucontext_t;

use crate::Global;
use crate::tasks;
use crate::threads::Fresh;

/// What stands under a stack and refuses every access. A frame can be as large as this without
/// touching it first.
pub(crate) const GUARD: usize = 1 << 20;
/// The size of a stack when the system gives no limit.
const USUAL_SIZE: usize = 8 << 20;

/// Where a stack that does not run goes on. It stands in the function that left this stack.
type Place = *mut ucontext_t;

struct Stacks {
	/// The calls that wait, each with what tells whether it can go on.
	calls: Vec<(Box<dyn Fn() -> bool>, Place)>,
	/// The first stack of the thread, when it has nothing to do.
	first: Option<Place>,
	/// The other ones that have nothing to do.
	idle: Vec<Place>,
	/// The memory of all the stacks but the first.
	memory: Vec<*mut c_void>,
}

impl Fresh for Stacks {
	const FRESH: Self = Self {
		calls: Vec::new(),
		first: None,
		idle: Vec::new(),
		memory: Vec::new(),
	};
}

impl Drop for Stacks {
	fn drop(&mut self) {
		for &memory in &self.memory {
			// SAFETY: the thread has its first stack again, and nothing goes back to the other ones.
			unsafe { libc::munmap(memory, GUARD + size()) };
			TOTAL.fetch_sub(GUARD + size(), Relaxed);
		}
	}
}

static STACKS: Global<Stacks> = Global::new();
/// The size of the new stacks of every thread.
static TOTAL: AtomicUsize = AtomicUsize::new(0);

/// What the system lets the program take, if it has a limit.
fn limit(resource: libc::__rlimit_resource_t) -> Option<usize> {
	let mut limit = MaybeUninit::<libc::rlimit>::uninit();
	// SAFETY: the system fills the limit when it gives zero.
	let limit = unsafe {
		let failure = libc::getrlimit(resource, limit.as_mut_ptr());
		(failure == 0).then(|| limit.assume_init().rlim_cur)
	};
	let limit = limit.filter(|limit| *limit != libc::RLIM_INFINITY);
	limit.map(|limit| limit as usize)
}

/// The most that a stack takes.
pub(crate) fn size() -> usize {
	limit(libc::RLIMIT_STACK).unwrap_or(USUAL_SIZE)
}

/// Whether the new stacks can take this much together. They only use the pages that they reach, but
/// the system counts all of them. The values of the program keep half of what it allows.
fn has_room(size: usize) -> bool {
	let limits = [libc::RLIMIT_DATA, libc::RLIMIT_AS].into_iter();
	limits.filter_map(limit).all(|limit| size <= limit / 2)
}

impl Stacks {
	/// A call that can go on. Without any, the turns belong to the first stack of the thread, the only
	/// one that knows when they end.
	fn next(&mut self) -> Option<Place> {
		let ready = self.calls.iter().position(|(is_over, _)| is_over());
		let call = ready.map(|position| self.calls.remove(position).1);
		call.or_else(|| self.first.take())
	}
}

/// Gives the turns of the lane on another stack until the call that runs can go on. Without room for
/// one more, the turns go on above this call, which then also waits for the calls that they make.
pub(crate) fn wait(is_over: Box<dyn Fn() -> bool>) {
	loop {
		let next = STACKS.with(|stacks| stacks.next().or_else(|| stacks.idle.pop()));
		if let Some(next) = next.or_else(create) {
			return leave(next, |stacks, own| stacks.calls.push((is_over, own)));
		}
		tasks::give_turn();
		tasks::end_turn();
		if is_over() {
			return;
		}
	}
}

/// Goes on with every call that can, between two turns.
pub(crate) fn go_on(is_first: bool) {
	while let Some(next) = STACKS.with(Stacks::next) {
		leave(next, |stacks, own| match is_first {
			true => stacks.first = Some(own),
			false => stacks.idle.push(own),
		});
	}
}

/// Goes to another stack, once `keep` has noted how to come back.
fn leave(next: Place, keep: impl FnOnce(&mut Stacks, Place)) {
	#[cfg(feature = "program")]
	let addresses = crate::program::set_stack(None);
	let mut own = MaybeUninit::uninit();
	STACKS.with(|stacks| keep(stacks, own.as_mut_ptr()));
	// SAFETY: `next` stands in a function that has not returned or at the start of a new stack, and
	// nothing else goes to it. The same holds for `own` until the call returns.
	unsafe { libc::swapcontext(own.as_mut_ptr(), next) };
	#[cfg(feature = "program")]
	crate::program::set_stack(addresses);
}

/// Makes a stack that gives turns, unless the program has too many of them.
fn create() -> Option<Place> {
	extern "C" fn give_turns() {
		#[cfg(feature = "program")]
		STACKS.with(|stacks| {
			let start = *stacks.memory.last().expect("the stack that starts") as usize;
			crate::program::set_stack(Some(start..start + GUARD + size()));
		});
		loop {
			tasks::give_turn();
			tasks::end_turn();
			go_on(false);
		}
	}

	let size = GUARD + size();
	if !has_room(TOTAL.fetch_add(size, Relaxed) + size) {
		TOTAL.fetch_sub(size, Relaxed);
		return None;
	}
	// SAFETY: the memory is new. The first place stands at its end that the stack reaches last, and
	// nothing reads it once the stack runs.
	unsafe {
		let kind = libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_NORESERVE | libc::MAP_STACK;
		let access = libc::PROT_READ | libc::PROT_WRITE;
		let memory = libc::mmap(null_mut(), size, access, kind, -1, 0);
		if memory == libc::MAP_FAILED {
			TOTAL.fetch_sub(size, Relaxed);
			return None;
		}
		STACKS.with(|stacks| stacks.memory.push(memory));
		libc::mprotect(memory, GUARD, libc::PROT_NONE);
		let start = memory.byte_add(GUARD);
		let place = start.cast::<ucontext_t>();
		libc::getcontext(place);
		(*place).uc_stack.ss_sp = start;
		(*place).uc_stack.ss_size = size - GUARD;
		(*place).uc_link = null_mut();
		libc::makecontext(place, give_turns, 0);
		Some(place)
	}
}

/// Forgets the stacks of the first thread, for the search of leaks.
#[cfg(feature = "checked")]
pub(crate) fn forget() {
	drop(STACKS.take());
}
