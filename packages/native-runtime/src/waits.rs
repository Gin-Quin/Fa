//! How a thread waits for another one: `design/threads.md`.

use alloc::collections::{BTreeMap, BTreeSet};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::*};

use crate::locks::{Shared, look, sleep, wake as wake_thread};
use crate::stop;

/// The number of a wait, which no other thread gives.
pub(crate) fn ticket() -> u64 {
	static TICKETS: AtomicU64 = AtomicU64::new(0);
	TICKETS.fetch_add(1, Relaxed) + 1
}

/// The waits of the threads for one another.
struct Waits {
	/// How many threads have work.
	threads: u64,
	/// The tickets that keep one of them, with its call.
	waiting: BTreeMap<u64, Waiter>,
	/// Those that were woken before their wait. Some belong to tasks that the loop keeps waiting.
	woken: BTreeSet<u64>,
}

static WAITS: Shared<Waits> = Shared::new(Waits {
	threads: 0,
	waiting: BTreeMap::new(),
	woken: BTreeSet::new(),
});

/// The state of a call that waits, which its thread keeps.
struct Waiter(*const AtomicU32);

// SAFETY: the call lasts until the state is `WOKEN`, and the one that writes this takes it.
unsafe impl Send for Waiter {}

const LOOKING: u32 = 0;
const ASLEEP: u32 = 1;
const WOKEN: u32 = 2;

impl Waits {
	/// Stops the program when nobody is left to wake the threads that wait.
	fn check(&self) {
		if self.threads > 0 && self.waiting.len() as u64 == self.threads {
			stop::blocked_forever();
		}
	}
}

/// Another thread has work.
pub(crate) fn enter() {
	WAITS.with(|waits| waits.threads += 1);
}

/// A thread has no more work.
pub(crate) fn leave() {
	WAITS.with(|waits| {
		waits.threads -= 1;
		waits.check();
	});
}

/// The tickets that no thread waited for, once a single one is left.
pub(crate) fn close() -> BTreeSet<u64> {
	WAITS.with(|waits| {
		// An empty map keeps a block.
		waits.waiting = BTreeMap::new();
		core::mem::take(&mut waits.woken)
	})
}

/// Keeps the thread until another one wakes this ticket.
pub(crate) fn wait(ticket: u64) {
	let state = AtomicU32::new(LOOKING);
	let is_woken = WAITS.with(|waits| {
		let is_woken = waits.woken.remove(&ticket);
		if !is_woken {
			waits.waiting.insert(ticket, Waiter(&raw const state));
			waits.check();
		}
		is_woken
	});
	if is_woken
		|| look(|| state.load(Acquire) == WOKEN)
		|| (state.compare_exchange(LOOKING, ASLEEP, Acquire, Acquire)).is_err()
	{
		return;
	}
	while state.load(Acquire) != WOKEN {
		sleep(&state, ASLEEP);
	}
}

pub(crate) fn wake(ticket: u64) {
	WAITS.with(|waits| {
		let Some(Waiter(state)) = waits.waiting.remove(&ticket) else {
			waits.woken.insert(ticket);
			return;
		};
		// SAFETY: the call keeps its state until this change.
		if unsafe { &*state }.swap(WOKEN, Release) == ASLEEP {
			wake_thread(state);
		}
	});
}
