//! How a thread waits for another one: `design/threads.md`.

use alloc::collections::{BTreeMap, BTreeSet};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::*};

use crate::locks::{Shared, look, sleep, wake as wake_thread};
use crate::stop;
use crate::threads::lane;
use crate::workers::{self, HELPER, LANES};

/// The number of a wait, which no other thread gives. It holds the lane that waits.
pub(crate) fn ticket() -> u64 {
	static TICKETS: AtomicU64 = AtomicU64::new(0);
	(TICKETS.fetch_add(1, Relaxed) + 1) * LANES as u64 + lane() as u64
}

/// The lane that waits with this ticket, or [`HELPER`].
pub(crate) fn lane_of(ticket: u64) -> usize {
	ticket as usize % LANES
}

/// How many threads can go on. One that only another thread can wake does not count, from its sleep
/// to the call that wakes it.
static ACTIVE: AtomicU32 = AtomicU32::new(1);

/// One more thread can go on. The one that starts or wakes it counts it.
pub(crate) fn add_active() {
	ACTIVE.fetch_add(1, Relaxed);
}

/// The thread sleeps or ends. Stops the program when nobody is left to wake the other ones.
pub(crate) fn end_active() {
	if ACTIVE.fetch_sub(1, Relaxed) == 1 {
		match workers::are_open() {
			true => stop::nothing_to_run(),
			false => stop::blocked_forever(),
		}
	}
}

/// What a lane does with a ticket.
#[derive(Clone, Copy)]
pub(crate) struct Lanes {
	/// Keeps the code that runs until the ticket is woken, while the other workers go on.
	pub wait: fn(u64),
	pub wake: fn(u64),
}

/// The waits of the threads for one another.
struct Waits {
	/// The tickets that keep one of them, with its call.
	waiting: BTreeMap<u64, Waiter>,
	/// Those that were woken before their wait. Some belong to tasks that the loop keeps waiting.
	woken: BTreeSet<u64>,
	/// The first lane fills it, so a program that only has loops does not contain the workers.
	lanes: Option<Lanes>,
}

static WAITS: Shared<Waits> = Shared::new(Waits {
	waiting: BTreeMap::new(),
	woken: BTreeSet::new(),
	lanes: None,
});

/// The state of a call that waits, which its thread keeps.
struct Waiter(*const AtomicU32);

// SAFETY: the call lasts until the state is `WOKEN`, and the one that writes this takes it.
unsafe impl Send for Waiter {}

const LOOKING: u32 = 0;
const ASLEEP: u32 = 1;
const WOKEN: u32 = 2;

/// The tickets that no thread waited for, once a single one is left.
pub(crate) fn close() -> BTreeSet<u64> {
	WAITS.with(|waits| {
		// An empty map keeps a block.
		waits.waiting = BTreeMap::new();
		core::mem::take(&mut waits.woken)
	})
}

pub(crate) fn open_lanes(lanes: Lanes) {
	WAITS.with(|waits| waits.lanes = Some(lanes));
}

/// What to do with a ticket of this lane. Nothing for a thread without a lane.
pub(crate) fn lanes(lane: usize) -> Option<Lanes> {
	let is_lane = workers::are_open() && lane != HELPER;
	is_lane.then(|| WAITS.with(|waits| waits.lanes)).flatten()
}

/// Keeps the code that runs until another thread wakes this ticket.
pub(crate) fn wait(ticket: u64) {
	if let Some(lanes) = lanes(lane()) {
		return (lanes.wait)(ticket);
	}
	let state = AtomicU32::new(LOOKING);
	let is_woken = WAITS.with(|waits| {
		let is_woken = waits.woken.remove(&ticket);
		if !is_woken {
			waits.waiting.insert(ticket, Waiter(&raw const state));
			end_active();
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
	if let Some(lanes) = lanes(lane_of(ticket)) {
		return (lanes.wake)(ticket);
	}
	WAITS.with(|waits| {
		let Some(Waiter(state)) = waits.waiting.remove(&ticket) else {
			waits.woken.insert(ticket);
			return;
		};
		add_active();
		// SAFETY: the call keeps its state until this change.
		if unsafe { &*state }.swap(WOKEN, Release) == ASLEEP {
			wake_thread(state);
		}
	});
}
