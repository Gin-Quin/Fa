//! The order in which tasks get their turns: `design/intermediate-representation.md`, section 3.5.

use alloc::collections::BTreeMap;

/// How many ready tasks in a row can run while a task that yielded waits.
const SHARE: u32 = 16;

/// What a wait for several tasks answers before its end, instead of a position. The native code
/// and its runtime share it.
pub const WAITS: i64 = -2;

/// The tasks that wait for a turn. A time is a number of units that the engine chooses.
pub struct Turns<Task> {
	/// By the order of the calls, as the other queues.
	ready: BTreeMap<u64, Task>,
	yielded: BTreeMap<u64, Task>,
	/// By end time first.
	sleeping: BTreeMap<(u64, u64), Task>,
	/// By ticket: another task wakes them.
	parked: BTreeMap<u64, Task>,
	calls: u64,
	tickets: u64,
	/// How many turns in a row went to ready tasks while one that yielded waited.
	ready_turns: u32,
}

/// Where a task waits for its turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
	Ready(u64),
	Yielded(u64),
	Sleeping(u64, u64),
	Parked(u64),
}

impl<Task> Default for Turns<Task> {
	fn default() -> Self {
		Self::EMPTY
	}
}

impl<Task> Turns<Task> {
	pub const EMPTY: Self = Self {
		ready: BTreeMap::new(),
		yielded: BTreeMap::new(),
		sleeping: BTreeMap::new(),
		parked: BTreeMap::new(),
		calls: 0,
		tickets: 0,
		ready_turns: 0,
	};

	/// A number that no other call has.
	fn call(&mut self) -> u64 {
		self.calls += 1;
		self.calls
	}

	/// The number of a wait to come, for the task that will end it.
	pub fn ticket(&mut self) -> u64 {
		self.tickets += 1;
		self.tickets
	}

	/// A new task, or one whose wait has ended.
	pub fn make_ready(&mut self, task: Task) -> Place {
		let call = self.call();
		self.ready.insert(call, task);
		Place::Ready(call)
	}

	/// Lets the other tasks run first.
	pub fn give_turn(&mut self, task: Task) -> Place {
		let call = self.call();
		self.yielded.insert(call, task);
		Place::Yielded(call)
	}

	pub fn sleep_until(&mut self, end: u64, task: Task) -> Place {
		let call = self.call();
		self.sleeping.insert((end, call), task);
		Place::Sleeping(end, call)
	}

	/// Waits for a wake with this ticket.
	pub fn park(&mut self, ticket: u64, task: Task) -> Place {
		self.parked.insert(ticket, task);
		Place::Parked(ticket)
	}

	/// The task that waits with this ticket, unless it left.
	pub fn take_parked(&mut self, ticket: u64) -> Option<Task> {
		self.parked.remove(&ticket)
	}

	/// Forgets a task that waits.
	pub fn remove(&mut self, place: Place) {
		match place {
			Place::Ready(call) => drop(self.ready.remove(&call)),
			Place::Yielded(call) => drop(self.yielded.remove(&call)),
			Place::Sleeping(end, call) => drop(self.sleeping.remove(&(end, call))),
			Place::Parked(ticket) => drop(self.parked.remove(&ticket)),
		}
	}

	/// The next task whose sleep has ended. It becomes ready before the next turn.
	pub fn wake(&mut self, now: u64) -> Option<Task> {
		let first = self.sleeping.first_entry()?;
		(first.key().0 <= now).then(|| first.remove())
	}

	/// The task that has the next turn, or `None` when the others all sleep.
	pub fn next_turn(&mut self) -> Option<Task> {
		if self.yielded.is_empty() {
			self.ready_turns = 0;
		} else if self.ready_turns < SHARE && !self.ready.is_empty() {
			self.ready_turns += 1;
		} else {
			self.ready_turns = 0;
			return self.yielded.pop_first().map(|(_, task)| task);
		}
		self.ready.pop_first().map(|(_, task)| task)
	}

	/// When the first sleep ends.
	pub fn first_end(&self) -> Option<u64> {
		self.sleeping.first_key_value().map(|((end, _), _)| *end)
	}
}

#[cfg(test)]
mod tests {
	extern crate std;

	use std::vec::Vec;

	use super::*;

	fn order(turns: &mut Turns<u32>) -> Vec<u32> {
		core::iter::from_fn(|| turns.next_turn()).collect()
	}

	#[test]
	fn ready_tasks_go_first() {
		let mut turns = Turns::EMPTY;
		turns.give_turn(3);
		turns.make_ready(1);
		turns.make_ready(2);
		turns.give_turn(4);
		assert_eq!(order(&mut turns), [1, 2, 3, 4]);
	}

	#[test]
	fn a_yielded_task_waits_for_sixteen_ready_ones() {
		let mut turns = Turns::EMPTY;
		turns.give_turn(100);
		turns.give_turn(101);
		for task in 0..40 {
			turns.make_ready(task);
		}
		let order = order(&mut turns);
		let position = |task| order.iter().position(|other| *other == task);
		assert_eq!([position(100), position(101)], [Some(16), Some(33)]);
	}

	#[test]
	fn the_share_belongs_to_the_queue() {
		let mut turns = Turns::EMPTY;
		for task in 0..60 {
			turns.make_ready(task);
		}
		let skip = |turns: &mut Turns<u32>, count| {
			for _ in 0..count {
				turns.next_turn();
			}
		};
		// The turns before the first yield do not count.
		skip(&mut turns, 10);
		let cancelled = turns.give_turn(100);
		skip(&mut turns, 10);
		// The next task that yielded takes the place of a cancelled one.
		turns.give_turn(101);
		turns.remove(cancelled);
		let order = order(&mut turns);
		assert_eq!(order.iter().position(|task| *task == 101), Some(6));
	}

	#[test]
	fn a_ticket_wakes_one_task_once() {
		let mut turns = Turns::EMPTY;
		let [first, second] = [turns.ticket(), turns.ticket()];
		turns.park(first, 1);
		let left = turns.park(second, 2);
		assert_eq!(turns.next_turn(), None);
		turns.remove(left);
		assert_eq!(
			[first, first, second].map(|ticket| turns.take_parked(ticket)),
			[Some(1), None, None]
		);
	}

	#[test]
	fn sleeps_end_by_time_then_by_call() {
		let mut turns = Turns::EMPTY;
		turns.sleep_until(20, 1);
		turns.sleep_until(10, 2);
		turns.sleep_until(20, 3);
		let cancelled = turns.sleep_until(5, 4);
		turns.remove(cancelled);
		assert_eq!(turns.next_turn(), None);
		assert_eq!(turns.first_end(), Some(10));
		assert_eq!(
			[turns.wake(9), turns.wake(10), turns.wake(10)],
			[None, Some(2), None]
		);
		assert_eq!([turns.wake(30), turns.wake(30)], [Some(1), Some(3)]);
		assert_eq!(turns.first_end(), None);
	}
}
