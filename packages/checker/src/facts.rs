//! The facts at one point of a body (`design/checker.md` section 6): what the checker knows
//! about its integer and Boolean places. A fact is a bound `left − right <= maximum`. Only the
//! bounds against zero are kept for now, as one interval per place: the bounds between two
//! places come later, behind the same operations.

use std::collections::HashSet;

use crate::checked::LocalId;
use crate::intervals::Interval;

/// A value read from a place, with the number of times the place had been written then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Read {
	pub place: LocalId,
	pub writes: u32,
}

/// One side of a bound: its interval when it was computed, and the place it was read from, if
/// any. A place written since then counts by this interval only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side {
	pub interval: Interval,
	pub read: Option<Read>,
}

/// `left − right <= maximum`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bound {
	pub left: Side,
	pub right: Side,
	pub maximum: i128,
}

/// What a Boolean expression says when it is true.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Condition {
	Bound(Bound),
	Not(Box<Condition>),
	And(Box<Condition>, Box<Condition>),
	Or(Box<Condition>, Box<Condition>),
	/// A Boolean that says nothing: a call, a comparison of strings, a literal.
	Unknown,
}

/// Whether a bound holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proof {
	Always,
	Never,
	Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PlaceFacts {
	/// The range of the type of the place.
	range: Interval,
	interval: Interval,
	writes: u32,
}

/// The facts at one point of a body, for each place declared so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
	/// Indexed by local: `None` for a local that is not an integer or a Boolean.
	places: Vec<Option<PlaceFacts>>,
	is_reached: bool,
}

/// A bound is identified by its two terms, independently of its maximum.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Term {
	Zero,
	Place(LocalId),
}

/// The bounds a loop has lost on the ways back to its start.
#[derive(Default)]
pub struct DroppedBounds(HashSet<(Term, Term)>);

impl DroppedBounds {
	pub fn apply(&self, start: &mut Facts) {
		for &(left, right) in &self.0 {
			if let (Term::Place(place), Term::Zero) = (left, right)
				&& let Some(facts) = start.place_mut(place)
			{
				facts.interval.maximum = facts.range.maximum;
			}
			if let (Term::Zero, Term::Place(place)) = (left, right)
				&& let Some(facts) = start.place_mut(place)
			{
				facts.interval.minimum = facts.range.minimum;
			}
		}
	}

	/// Compare the joined ways back with the start. A write on an earlier round also
	/// invalidates a read from before the loop, even if neither bound changed.
	pub fn update(&mut self, start: &Facts, back: &Facts, exit: &mut Facts) -> bool {
		if !back.is_reached {
			return false;
		}
		let before = self.0.len();
		for (index, (first, last)) in start.places.iter().zip(&back.places).enumerate() {
			let (Some(first), Some(last)) = (first, last) else {
				continue;
			};
			let place = Term::Place(LocalId(index as u32));
			if last.interval.maximum > first.interval.maximum {
				self.0.insert((place, Term::Zero));
			}
			if last.interval.minimum < first.interval.minimum {
				self.0.insert((Term::Zero, place));
			}
			if let Some(Some(after)) = exit.places.get_mut(index) {
				after.writes = after.writes.max(last.writes);
			}
		}
		self.0.len() != before
	}
}

impl Side {
	/// A value known by its interval only.
	pub fn value(interval: Interval) -> Self {
		Side {
			interval,
			read: None,
		}
	}
}

impl Bound {
	/// `not (left − right <= maximum)` is `right − left <= −maximum − 1`.
	fn negation(self) -> Bound {
		Bound {
			left: self.right,
			right: self.left,
			maximum: -self.maximum - 1,
		}
	}
}

impl Condition {
	/// `left − right <= maximum`.
	pub fn at_most(left: Side, right: Side, maximum: i128) -> Self {
		Condition::Bound(Bound {
			left,
			right,
			maximum,
		})
	}

	/// `left == right`: two bounds.
	pub fn equal(left: Side, right: Side) -> Self {
		Condition::And(
			Box::new(Condition::at_most(left, right, 0)),
			Box::new(Condition::at_most(right, left, 0)),
		)
	}
}

impl Facts {
	/// The facts at the start of a body: reached, and no place yet.
	pub fn new() -> Self {
		Facts {
			places: Vec::new(),
			is_reached: true,
		}
	}

	/// Whether some way of running the code reaches this point.
	pub fn is_reached(&self) -> bool {
		self.is_reached
	}

	/// The code after a `return`, a `break`, a `continue` or a `loop` without `break`.
	pub fn never_reached(&mut self) {
		self.is_reached = false;
	}

	/// A new place, which holds any value of its type.
	pub fn declare(&mut self, place: LocalId, range: Interval) {
		let index = place.0 as usize;
		if self.places.len() <= index {
			self.places.resize(index + 1, None);
		}
		if let Some(facts) = self.places.get_mut(index) {
			*facts = Some(PlaceFacts {
				range,
				interval: range,
				writes: 0,
			});
		}
	}

	fn place(&self, place: LocalId) -> Option<&PlaceFacts> {
		self.places.get(place.0 as usize)?.as_ref()
	}

	fn place_mut(&mut self, place: LocalId) -> Option<&mut PlaceFacts> {
		self.places.get_mut(place.0 as usize)?.as_mut()
	}

	pub fn interval(&self, place: LocalId) -> Option<Interval> {
		Some(self.place(place)?.interval)
	}

	/// A value read from the place now.
	pub fn read(&self, place: LocalId) -> Option<Read> {
		let writes = self.place(place)?.writes;
		Some(Read { place, writes })
	}

	/// The place is written: it holds any value of its type again.
	pub fn forget(&mut self, place: LocalId) {
		if let Some(facts) = self.place_mut(place) {
			facts.interval = facts.range;
			facts.writes += 1;
		}
	}

	/// The place is written with this value.
	pub fn assign(&mut self, place: LocalId, value: Side) {
		self.forget(place);
		let (Some(interval), read) = (self.interval(place), self.read(place)) else {
			return;
		};
		let place = Side { interval, read };
		self.learn(Bound {
			left: place,
			right: value,
			maximum: 0,
		});
		self.learn(Bound {
			left: value,
			right: place,
			maximum: 0,
		});
	}

	/// The interval of a side now: the one of its place, unless the place was written since
	/// the side was read.
	fn current(&self, side: Side) -> Interval {
		let Some(read) = side.read else {
			return side.interval;
		};
		match self.place(read.place) {
			Some(facts) if facts.writes == read.writes => facts.interval,
			_ => side.interval,
		}
	}

	/// Whether the bound holds, from the facts alone.
	pub fn prove(&self, bound: Bound) -> Proof {
		let (left, right) = (self.current(bound.left), self.current(bound.right));
		if left.maximum - right.minimum <= bound.maximum {
			Proof::Always
		} else if left.minimum - right.maximum > bound.maximum {
			Proof::Never
		} else {
			Proof::Unknown
		}
	}

	/// The bound holds from here: each side that is a place takes the part of its interval
	/// that the other side allows. A bound that never holds leaves the intervals as they were,
	/// and the code is never reached.
	pub fn learn(&mut self, bound: Bound) {
		if self.prove(bound) == Proof::Never {
			self.is_reached = false;
			return;
		}
		let (left, right) = (self.current(bound.left), self.current(bound.right));
		self.narrow(
			bound.left,
			Interval {
				minimum: left.minimum,
				maximum: right.maximum + bound.maximum,
			},
		);
		self.narrow(
			bound.right,
			Interval {
				minimum: left.minimum - bound.maximum,
				maximum: right.maximum,
			},
		);
	}

	fn narrow(&mut self, side: Side, allowed: Interval) {
		let Some(read) = side.read else {
			return;
		};
		let Some(facts) = self.place_mut(read.place) else {
			return;
		};
		if facts.writes != read.writes {
			return;
		}
		let narrowed = facts.interval.intersection(allowed);
		// only a place compared with itself, like `x < x`, can be left without a value
		if narrowed.minimum > narrowed.maximum {
			self.is_reached = false;
		} else {
			facts.interval = narrowed;
		}
	}

	/// Two ways meet: each place holds what either way gives it. A way never reached does not
	/// count. A place declared on one way only is out of scope after the meeting.
	pub fn join(&mut self, other: Facts) {
		if !other.is_reached && self.is_reached {
			return;
		}
		if !self.is_reached && other.is_reached {
			*self = other;
			return;
		}
		self.places.truncate(other.places.len());
		for (facts, other) in self.places.iter_mut().zip(other.places) {
			*facts = match (*facts, other) {
				(Some(facts), Some(other)) => Some(PlaceFacts {
					range: facts.range,
					interval: facts.interval.hull(other.interval),
					writes: facts.writes.max(other.writes),
				}),
				_ => None,
			};
		}
	}

	/// The facts when the condition is true and when it is false, in one visit of its tree.
	pub fn outcomes(&self, condition: &Condition) -> (Facts, Facts) {
		match condition {
			Condition::Bound(bound) => (self.learned(*bound), self.learned(bound.negation())),
			Condition::Not(condition) => {
				let (when_true, when_false) = self.outcomes(condition);
				(when_false, when_true)
			}
			// the right side runs when the left side is true; either side may make it false
			Condition::And(left, right) => {
				let (left_true, mut when_false) = self.outcomes(left);
				let (when_true, right_false) = left_true.outcomes(right);
				when_false.join(right_false);
				(when_true, when_false)
			}
			Condition::Or(left, right) => {
				let (mut when_true, left_false) = self.outcomes(left);
				let (right_true, when_false) = left_false.outcomes(right);
				when_true.join(right_true);
				(when_true, when_false)
			}
			Condition::Unknown => (self.clone(), self.clone()),
		}
	}

	fn learned(&self, bound: Bound) -> Facts {
		let mut facts = self.clone();
		facts.learn(bound);
		facts
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const X: LocalId = LocalId(0);
	const Y: LocalId = LocalId(1);

	fn between(minimum: i128, maximum: i128) -> Interval {
		Interval { minimum, maximum }
	}

	/// `x` in 0..10 and `y` in −5..5.
	fn facts() -> Facts {
		let mut facts = Facts::new();
		facts.declare(X, between(0, 10));
		facts.declare(Y, between(-5, 5));
		facts
	}

	fn place(facts: &Facts, place: LocalId) -> Side {
		Side {
			interval: facts.interval(place).unwrap(),
			read: facts.read(place),
		}
	}

	fn exact(value: i128) -> Side {
		Side::value(Interval::exact(value))
	}

	#[test]
	fn a_bound_against_a_constant_narrows_the_place() {
		let mut facts = facts();
		let x = place(&facts, X);
		facts.learn(Bound {
			left: x,
			right: exact(0),
			maximum: 3,
		});
		assert_eq!(facts.interval(X), Some(between(0, 3)));
	}

	#[test]
	fn a_bound_between_two_places_narrows_both() {
		let mut facts = facts();
		let (x, y) = (place(&facts, X), place(&facts, Y));
		// x < y
		facts.learn(Bound {
			left: x,
			right: y,
			maximum: -1,
		});
		assert_eq!(facts.interval(X), Some(between(0, 4)));
		assert_eq!(facts.interval(Y), Some(between(1, 5)));
	}

	#[test]
	fn a_bound_that_contradicts_the_facts_leaves_the_code_unreached_and_the_intervals_as_they_were()
	{
		let mut facts = facts();
		let x = place(&facts, X);
		facts.learn(Bound {
			left: x,
			right: exact(0),
			maximum: -1,
		});
		assert!(!facts.is_reached());
		assert_eq!(facts.interval(X), Some(between(0, 10)));
	}

	#[test]
	fn a_bound_is_proved_always_never_or_unknown() {
		let facts = facts();
		let x = place(&facts, X);
		let at_most = |maximum| Bound {
			left: x,
			right: exact(0),
			maximum,
		};
		assert_eq!(facts.prove(at_most(10)), Proof::Always);
		assert_eq!(facts.prove(at_most(-1)), Proof::Never);
		assert_eq!(facts.prove(at_most(5)), Proof::Unknown);
	}

	#[test]
	fn a_place_written_since_it_was_read_counts_by_the_interval_read() {
		let mut facts = facts();
		let x = place(&facts, X);
		facts.assign(X, exact(5));
		facts.learn(Bound {
			left: exact(7),
			right: x,
			maximum: -1,
		});
		assert_eq!(facts.interval(X), Some(Interval::exact(5)));
		assert!(facts.is_reached());
	}

	#[test]
	fn forgetting_a_place_gives_it_the_range_of_its_type_again() {
		let mut facts = facts();
		facts.assign(X, exact(4));
		assert_eq!(facts.interval(X), Some(Interval::exact(4)));
		facts.forget(X);
		assert_eq!(facts.interval(X), Some(between(0, 10)));
		assert_eq!(facts.read(X).map(|read| read.writes), Some(2));
	}

	#[test]
	fn a_join_holds_both_ways_and_ignores_a_way_never_reached() {
		let mut first = facts();
		first.assign(X, exact(2));
		let mut second = facts();
		second.assign(X, exact(7));
		let mut joined = first.clone();
		joined.join(second.clone());
		assert_eq!(joined.interval(X), Some(between(2, 7)));
		second.never_reached();
		first.join(second);
		assert_eq!(first.interval(X), Some(Interval::exact(2)));
	}

	#[test]
	fn not_equal_to_zero_removes_zero_from_the_bottom_of_the_interval() {
		let facts = facts();
		let x = place(&facts, X);
		let condition = Condition::Not(Box::new(Condition::equal(x, exact(0))));
		let (when_true, when_false) = facts.outcomes(&condition);
		assert_eq!(when_true.interval(X), Some(between(1, 10)));
		assert_eq!(when_false.interval(X), Some(Interval::exact(0)));
	}

	#[test]
	fn and_is_false_when_either_side_is_false() {
		let facts = facts();
		let x = place(&facts, X);
		// 3 <= x and x <= 6
		let condition = Condition::And(
			Box::new(Condition::at_most(exact(3), x, 0)),
			Box::new(Condition::at_most(x, exact(6), 0)),
		);
		let (when_true, when_false) = facts.outcomes(&condition);
		assert_eq!(when_true.interval(X), Some(between(3, 6)));
		assert_eq!(when_false.interval(X), Some(between(0, 10)));
	}

	#[test]
	fn or_reads_its_right_side_with_the_left_side_false() {
		let facts = facts();
		let x = place(&facts, X);
		// x < 2 or x > 8
		let condition = Condition::Or(
			Box::new(Condition::at_most(x, exact(2), -1)),
			Box::new(Condition::at_most(exact(8), x, -1)),
		);
		let (when_true, when_false) = facts.outcomes(&condition);
		assert_eq!(when_true.interval(X), Some(between(0, 10)));
		assert_eq!(when_false.interval(X), Some(between(2, 8)));
	}

	#[test]
	fn an_outcome_that_contradicts_the_facts_is_never_reached() {
		let facts = facts();
		let x = place(&facts, X);
		let (when_true, when_false) = facts.outcomes(&Condition::at_most(x, exact(20), 0));
		assert!(when_true.is_reached());
		assert!(!when_false.is_reached());
	}
}
