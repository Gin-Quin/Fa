//! What the workers show to the others: `design/threads.md`.
//!
//! The values that the last action of a worker left stand in an environment that nothing changes. A
//! lane whose observers read them has a mirror: the values that it knows, and their source. The end
//! of an action asks such a lane to look again, and only this lane touches its mirror.

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::mem::{replace, take};

use crate::Global;
use crate::environments::{Environment, fa_environment_copy, fa_environment_release};
use crate::locks::Shared;
use crate::observers::{self, Source};
use crate::strings::forget_any_cursor;
use crate::threads::lane;
use crate::workers::{self, Worker};

/// An owner of the values that a worker showed once.
struct Values(*mut Environment);

/// Gives the values that a worker shows now, from its handle.
type Collect = unsafe extern "C" fn(*mut Environment) -> *mut Environment;

/// Tells which values differ: one bit for each, the last of them for all those that have none.
type Compare = unsafe extern "C" fn(*mut Environment, *mut Environment) -> u64;

pub(crate) struct Shown {
	collect: Collect,
	compare: Compare,
	state: Shared<State>,
}

struct State {
	values: Values,
	followers: Vec<Follower>,
}

/// A lane that has a mirror of the worker.
struct Follower {
	lane: usize,
	follow: Follow,
	/// Whether a message already asks it to look again.
	is_told: bool,
}

/// Looks again at a worker. A program that never reads one does not contain its code.
pub(crate) type Follow = fn(&Arc<Shown>);

struct Mirror {
	values: Values,
	/// Each value is the part at its position.
	source: Rc<Source>,
}

// SAFETY: nothing changes the values, and each thread can be the last owner.
unsafe impl Send for Values {}

/// The mirrors of this lane, by the addresses of what they show.
static MIRRORS: Global<BTreeMap<*const Shown, Mirror>> = Global::new();

impl Clone for Values {
	fn clone(&self) -> Self {
		// SAFETY: this owner keeps the environment.
		Self(unsafe { fa_environment_copy(self.0) })
	}
}

impl Drop for Values {
	fn drop(&mut self) {
		// SAFETY: this was an owner of the environment.
		unsafe { fa_environment_release(self.0) }
	}
}

impl Values {
	/// The environment for generated code, which releases it.
	fn give(self) -> *mut Environment {
		core::mem::ManuallyDrop::new(self).0
	}
}

impl Shown {
	fn collect(&self, handle: *mut Environment) -> Values {
		// SAFETY: the generator wrote the function for this worker, and the caller lends the handle.
		Values(unsafe { (self.collect)(handle) })
	}

	fn differences(&self, one: &Values, other: &Values) -> u64 {
		// SAFETY: the generator wrote both functions for this worker.
		unsafe { (self.compare)(one.0, other.0) }
	}

	/// Shows together what an action that ends has changed.
	pub(crate) fn update(self: &Arc<Self>, handle: *mut Environment) {
		let values = self.collect(handle);
		self.state.with(|state| {
			let last = replace(&mut state.values, values);
			if state.followers.is_empty() || self.differences(&last, &state.values) == 0 {
				return;
			}
			for follower in &mut state.followers {
				if !replace(&mut follower.is_told, true) {
					workers::ask(follower.lane, follower.follow, self.clone());
				}
			}
		});
	}
}

/// Makes the worker that stands after its contents. One that shows nothing has no functions.
///
/// # Safety
/// The block of the handle has room for the worker, and its contents are there.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_worker_open(
	handle: *mut Environment,
	worker: *mut Worker,
	collect: Option<Collect>,
	compare: Option<Compare>,
) {
	let shown = collect.zip(compare).map(|(collect, compare)| {
		Arc::new(Shown {
			collect,
			compare,
			state: Shared::new(State {
				// SAFETY: the caller lends the handle.
				values: Values(unsafe { collect(handle) }),
				followers: Vec::new(),
			}),
		})
	});
	// SAFETY: the caller gives the place.
	unsafe { worker.write(Worker::new(shown)) };
}

/// Forgets what a worker showed, with its last handle. Nothing can read it any more.
///
/// # Safety
/// The worker shows something, and nothing uses it afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_worker_close(worker: *mut Worker) {
	// SAFETY: the caller gives the worker.
	let worker = unsafe { worker.read() };
	let shown = worker.shown().expect("something to show");
	let followers = shown.state.with(|state| take(&mut state.followers));
	for follower in followers {
		if follower.lane == lane() {
			(follower.follow)(shown);
		} else if workers::are_open() {
			workers::ask(follower.lane, follower.follow, shown.clone());
		}
	}
}

/// Gives the values that this lane knows of a worker, and the caller releases them. The observer
/// that runs depends on the one at this position.
#[unsafe(no_mangle)]
pub extern "C" fn fa_worker_read(worker: &Worker, position: usize) -> *mut Environment {
	// Another thread can have written a text in a block that this one knew.
	forget_any_cursor();
	let shown = worker.shown().expect("something to show");
	let known = MIRRORS.with(|mirrors| {
		let key = Arc::as_ptr(shown);
		if observers::is_observing() && !mirrors.contains_key(&key) {
			let mirror = Mirror {
				values: shown.state.with(|state| {
					state.followers.push(Follower {
						lane: lane(),
						follow,
						is_told: false,
					});
					state.values.clone()
				}),
				source: Rc::default(),
			};
			mirrors.insert(key, mirror);
		}
		let mirror = mirrors.get(&key)?;
		Some((mirror.source.clone(), mirror.values.clone()))
	});
	let Some((source, values)) = known else {
		return shown.state.with(|state| state.values.clone()).give();
	};
	observers::read_position(&source, position);
	values.give()
}

/// Brings the mirror of this lane up to date, or forgets it when no observer or no worker is left.
fn follow(shown: &Arc<Shown>) {
	let key = Arc::as_ptr(shown);
	let known = MIRRORS.with(|mirrors| {
		let mirror = mirrors.get_mut(&key)?;
		let is_read = mirror.source.has_parts();
		let values = shown.state.with(|state| {
			let mut followers = state.followers.iter();
			let place = followers.position(|follower| follower.lane == lane())?;
			if !is_read {
				state.followers.swap_remove(place);
				return None;
			}
			state.followers[place].is_told = false;
			Some(state.values.clone())
		});
		let Some(values) = values else {
			mirrors.remove(&key);
			return None;
		};
		let last = replace(&mut mirror.values, values);
		let differences = shown.differences(&last, &mirror.values);
		Some((mirror.source.clone(), differences))
	});
	if let Some((source, differences)) = known {
		let is_different = |position: &usize| differences >> position & 1 == 1;
		observers::change_positions(&source, (0..64).filter(is_different));
	}
}

/// Forgets the mirrors of the first lane, for the search of leaks.
#[cfg(feature = "checked")]
pub(crate) fn forget() {
	drop(MIRRORS.with(take));
}
