//! The facts at one point of a body (`design/checker.md` section 6): what the checker knows
//! about its integer and Boolean places. A fact is a bound `left − right <= maximum` between two
//! terms, each a place or zero. The bounds against zero are one interval per place. A bound
//! between two places is kept when it says more than their intervals. The set is closed: what a
//! chain of bounds gives is stored as each bound is learned, so a question needs no search.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::checked::LocalId;
use crate::intervals::Interval;

/// A value read from a place, with the number of times the place had been written then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Read {
	pub place: LocalId,
	pub writes: u32,
}

/// One side of a bound: its interval when it was computed, and the place it was read from, if
/// any, with the constant added to that place. A place written since then counts by this
/// interval only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side {
	pub interval: Interval,
	pub read: Option<Read>,
	pub offset: i128,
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
	/// `left − right <= maximum` between two places, the tightest known.
	relations: BTreeMap<(LocalId, LocalId), i128>,
	is_reached: bool,
}

/// A term of a bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Term {
	Zero,
	Place(LocalId),
}

/// The bounds a loop has lost on the ways back to its start.
#[derive(Default)]
pub struct DroppedBounds {
	/// Identified by their two terms, independently of their maximum.
	dropped: HashSet<(Term, Term)>,
	/// The pairs of places related at the start of the loop or on a way back: the start keeps
	/// what its entrance knows of each one that is not dropped.
	pairs: BTreeSet<(LocalId, LocalId)>,
}

impl DroppedBounds {
	/// The facts at the start of the loop: those of its entrance without the dropped bounds, and
	/// everything that the bounds kept between two places still give.
	pub fn apply(&self, start: &mut Facts) {
		let kept: Vec<_> = start
			.relations
			.keys()
			.chain(&self.pairs)
			.filter(|(left, right)| {
				let pair = (Term::Place(*left), Term::Place(*right));
				!self.dropped.contains(&pair)
			})
			.filter_map(|&(left, right)| {
				let maximum = start.tightest(Term::Place(left), Term::Place(right))?;
				Some(((left, right), maximum))
			})
			.collect();
		for &(left, right) in &self.dropped {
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
		start.rebuild(kept);
	}

	/// Compare the joined ways back with the start. A write on an earlier round also
	/// invalidates a read from before the loop, even if neither bound changed.
	pub fn update(&mut self, start: &Facts, back: &Facts, exit: &mut Facts) -> bool {
		if !back.is_reached {
			return false;
		}
		let before = (self.dropped.len(), self.pairs.len());
		for (index, (first, last)) in start.places.iter().zip(&back.places).enumerate() {
			let (Some(first), Some(last)) = (first, last) else {
				continue;
			};
			let place = Term::Place(LocalId(index as u32));
			if last.interval.maximum > first.interval.maximum {
				self.dropped.insert((place, Term::Zero));
			}
			if last.interval.minimum < first.interval.minimum {
				self.dropped.insert((Term::Zero, place));
			}
			if let Some(Some(after)) = exit.places.get_mut(index) {
				after.writes = after.writes.max(last.writes);
			}
		}
		for &(left, right) in start.relations.keys().chain(back.relations.keys()) {
			let pair = (Term::Place(left), Term::Place(right));
			let (Some(first), Some(last)) = (
				start.tightest(pair.0, pair.1),
				back.tightest(pair.0, pair.1),
			) else {
				continue;
			};
			self.pairs.insert((left, right));
			if last > first {
				self.dropped.insert(pair);
			}
		}
		(self.dropped.len(), self.pairs.len()) != before
	}
}

impl Side {
	/// A value known by its interval only.
	pub fn value(interval: Interval) -> Self {
		Side {
			interval,
			read: None,
			offset: 0,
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

	/// A Boolean is true: it is 1. This says nothing of a value without a place, like the
	/// result of a call, and never holds for the literal `false`.
	pub fn holds(boolean: Side) -> Self {
		Condition::at_most(Side::value(Interval::exact(0)), boolean, -1)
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
			relations: BTreeMap::new(),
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

	/// The place is written: it holds any value of its type again, and its bounds with the other
	/// places are gone. What a chain through it gave them stays.
	pub fn forget(&mut self, place: LocalId) {
		if let Some(facts) = self.place_mut(place) {
			facts.interval = facts.range;
			facts.writes += 1;
		}
		self.relations
			.retain(|&(left, right), _| left != place && right != place);
	}

	/// The place is written with this value. A value that is the place itself plus a constant
	/// moves every bound of the place by that constant.
	pub fn assign(&mut self, place: LocalId, value: Side) {
		if let (Term::Place(source), added) = self.term(value)
			&& source == place
		{
			self.shift(place, added.minimum);
			return;
		}
		self.forget(place);
		let (Some(interval), read) = (self.interval(place), self.read(place)) else {
			return;
		};
		let place = Side {
			interval,
			read,
			offset: 0,
		};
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

	/// The place gains `offset`, which the operation computed exactly.
	fn shift(&mut self, place: LocalId, offset: i128) {
		if let Some(facts) = self.place_mut(place) {
			facts.interval = Interval {
				minimum: facts.interval.minimum + offset,
				maximum: facts.interval.maximum + offset,
			};
			facts.writes += 1;
		}
		for (&(left, right), maximum) in &mut self.relations {
			if left == place {
				*maximum += offset;
			} else if right == place {
				*maximum -= offset;
			}
		}
	}

	/// A side now: its term, and the interval of what it adds to that term. A place written
	/// since the side was read counts by the interval read.
	fn term(&self, side: Side) -> (Term, Interval) {
		match side.read {
			Some(read)
				if self
					.place(read.place)
					.is_some_and(|facts| facts.writes == read.writes) =>
			{
				(Term::Place(read.place), Interval::exact(side.offset))
			}
			_ => (Term::Zero, side.interval),
		}
	}

	fn term_interval(&self, term: Term) -> Option<Interval> {
		match term {
			Term::Zero => Some(Interval::exact(0)),
			Term::Place(place) => self.interval(place),
		}
	}

	/// The tightest known `left − right <= maximum`: the bound stored for the pair, or else the
	/// one their intervals give. `None` for a place without facts.
	fn tightest(&self, left: Term, right: Term) -> Option<i128> {
		let through_zero = self.term_interval(left)?.maximum - self.term_interval(right)?.minimum;
		Some(match (left, right) {
			_ if left == right => 0,
			(Term::Place(first), Term::Place(second)) => self
				.relations
				.get(&(first, second))
				.map_or(through_zero, |&stored| stored.min(through_zero)),
			_ => through_zero,
		})
	}

	/// The bound stored for two places, when it says more than their intervals.
	fn relation(&self, left: LocalId, right: LocalId) -> Option<i128> {
		let stored = *self.relations.get(&(left, right))?;
		let through_zero = self.interval(left)?.maximum - self.interval(right)?.minimum;
		(stored < through_zero).then_some(stored)
	}

	/// Whether the bound holds, from the facts alone.
	pub fn prove(&self, bound: Bound) -> Proof {
		let ((left, left_added), (right, right_added)) =
			(self.term(bound.left), self.term(bound.right));
		let (Some(at_most), Some(reverse)) =
			(self.tightest(left, right), self.tightest(right, left))
		else {
			return Proof::Unknown;
		};
		if at_most + left_added.maximum - right_added.minimum <= bound.maximum {
			Proof::Always
		} else if -reverse + left_added.minimum - right_added.maximum > bound.maximum {
			Proof::Never
		} else {
			Proof::Unknown
		}
	}

	/// The bound holds from here, with everything that the chains through it give. A bound
	/// that never holds leaves the facts as they were, and the code is never reached.
	pub fn learn(&mut self, bound: Bound) {
		if self.prove(bound) == Proof::Never {
			self.is_reached = false;
			return;
		}
		let ((left, left_added), (right, right_added)) =
			(self.term(bound.left), self.term(bound.right));
		self.add(
			left,
			right,
			bound.maximum - left_added.minimum + right_added.maximum,
		);
	}

	/// `left − right <= maximum`, which the facts allow. The set is closed, so a new chain is a
	/// bound to `left`, this one, then a bound from `right`. Only the terms stored against `left`
	/// and `right`, zero and themselves can start or end one: a chain through zero at both ends
	/// would need `left − right` below what the intervals allow.
	fn add(&mut self, left: Term, right: Term, maximum: i128) {
		if self
			.tightest(left, right)
			.is_none_or(|known| known <= maximum)
		{
			return;
		}
		let sources = self.chained(left, |&(source, target)| (target, source));
		let targets = self.chained(right, |&pair| pair);
		let mut chains = Vec::with_capacity(sources.len() * targets.len());
		for &source in &sources {
			for &target in &targets {
				if let (false, Some(to_left), Some(from_right)) = (
					source == target,
					self.tightest(source, left),
					self.tightest(right, target),
				) {
					chains.push((source, target, to_left + maximum + from_right));
				}
			}
		}
		// the intervals first, so that a bound between two places is kept only when it says more
		for &(source, target, maximum) in &chains {
			match (source, target) {
				(Term::Place(place), Term::Zero) => {
					if let Some(facts) = self.place_mut(place) {
						facts.interval.maximum = facts.interval.maximum.min(maximum);
					}
				}
				(Term::Zero, Term::Place(place)) => {
					if let Some(facts) = self.place_mut(place) {
						facts.interval.minimum = facts.interval.minimum.max(-maximum);
					}
				}
				_ => {}
			}
		}
		for (source, target, maximum) in chains {
			if let (Term::Place(first), Term::Place(second)) = (source, target)
				&& self
					.tightest(source, target)
					.is_some_and(|known| maximum < known)
			{
				self.relations.insert((first, second), maximum);
			}
		}
	}

	/// The term itself, and for a place, zero and every place it is stored with: `ends` turns a
	/// stored pair into `(term, other place)`.
	fn chained(
		&self,
		term: Term,
		ends: impl Fn(&(LocalId, LocalId)) -> (LocalId, LocalId),
	) -> Vec<Term> {
		let mut terms = vec![term];
		if let Term::Place(place) = term {
			terms.push(Term::Zero);
			let others = self.relations.keys().map(ends);
			terms.extend(
				others
					.filter(|&(first, _)| first == place)
					.map(|(_, other)| Term::Place(other)),
			);
		}
		terms
	}

	/// The facts of the intervals alone, with these bounds between two places learned again.
	fn rebuild(&mut self, bounds: Vec<((LocalId, LocalId), i128)>) {
		self.relations.clear();
		for ((left, right), maximum) in bounds {
			self.add(Term::Place(left), Term::Place(right), maximum);
		}
	}

	/// Two ways meet: each place holds what either way gives it, and each pair of places that
	/// either way relates keeps the larger of its two tightest bounds. A way never reached does
	/// not count. A place declared on one way only is out of scope after the meeting.
	pub fn join(&mut self, other: Facts) {
		if !other.is_reached && self.is_reached {
			return;
		}
		if !self.is_reached && other.is_reached {
			*self = other;
			return;
		}
		let pairs: BTreeSet<(LocalId, LocalId)> = self
			.relations
			.keys()
			.chain(other.relations.keys())
			.copied()
			.filter(|&(left, right)| {
				self.relation(left, right).is_some() || other.relation(left, right).is_some()
			})
			.collect();
		let joined = pairs
			.into_iter()
			.filter_map(|(left, right)| {
				let (left_term, right_term) = (Term::Place(left), Term::Place(right));
				let first = self.tightest(left_term, right_term)?;
				let second = other.tightest(left_term, right_term)?;
				Some(((left, right), first.max(second)))
			})
			.collect();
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
		self.rebuild(joined);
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

	/// The place plus `offset`, read now.
	fn plus(facts: &Facts, place: LocalId, offset: i128) -> Side {
		let interval = facts.interval(place).unwrap();
		Side {
			interval: between(interval.minimum + offset, interval.maximum + offset),
			read: facts.read(place),
			offset,
		}
	}

	fn place(facts: &Facts, place: LocalId) -> Side {
		plus(facts, place, 0)
	}

	fn exact(value: i128) -> Side {
		Side::value(Interval::exact(value))
	}

	fn at_most(left: Side, right: Side, maximum: i128) -> Bound {
		Bound {
			left,
			right,
			maximum,
		}
	}

	/// Places 0 to `count − 1`, each of any `Integer` of the native target.
	fn unbounded(count: u32) -> Facts {
		let mut facts = Facts::new();
		for index in 0..count {
			facts.declare(LocalId(index), between(-(1 << 63), (1 << 63) - 1));
		}
		facts
	}

	/// `left < right` between two places.
	fn learn_less(facts: &mut Facts, left: LocalId, right: LocalId) {
		let bound = at_most(place(facts, left), place(facts, right), -1);
		facts.learn(bound);
	}

	fn prove_at_most(facts: &Facts, left: LocalId, right: LocalId, maximum: i128) -> Proof {
		facts.prove(at_most(place(facts, left), place(facts, right), maximum))
	}

	#[test]
	fn a_bound_against_a_constant_narrows_the_place() {
		let mut facts = facts();
		facts.learn(at_most(place(&facts, X), exact(0), 3));
		assert_eq!(facts.interval(X), Some(between(0, 3)));
	}

	#[test]
	fn a_bound_between_two_places_narrows_both() {
		let mut facts = facts();
		learn_less(&mut facts, X, Y);
		assert_eq!(facts.interval(X), Some(between(0, 4)));
		assert_eq!(facts.interval(Y), Some(between(1, 5)));
	}

	#[test]
	fn a_bound_that_contradicts_the_facts_leaves_the_code_unreached_and_the_intervals_as_they_were()
	{
		let mut facts = facts();
		facts.learn(at_most(place(&facts, X), exact(0), -1));
		assert!(!facts.is_reached());
		assert_eq!(facts.interval(X), Some(between(0, 10)));
	}

	#[test]
	fn a_bound_is_proved_always_never_or_unknown() {
		let facts = facts();
		let x = place(&facts, X);
		assert_eq!(facts.prove(at_most(x, exact(0), 10)), Proof::Always);
		assert_eq!(facts.prove(at_most(x, exact(0), -1)), Proof::Never);
		assert_eq!(facts.prove(at_most(x, exact(0), 5)), Proof::Unknown);
	}

	#[test]
	fn a_place_written_since_it_was_read_counts_by_the_interval_read() {
		let mut facts = facts();
		let x = place(&facts, X);
		facts.assign(X, exact(5));
		facts.learn(at_most(exact(7), x, -1));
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

	#[test]
	fn a_bound_between_two_places_is_kept_only_when_it_says_more_than_their_intervals() {
		let mut facts = facts();
		// y − x <= 5 follows from the intervals
		facts.learn(at_most(place(&facts, Y), place(&facts, X), 5));
		assert!(facts.relations.is_empty());
		learn_less(&mut facts, X, Y);
		assert_eq!(facts.relations.get(&(X, Y)), Some(&-1));
		assert_eq!(prove_at_most(&facts, X, Y, -1), Proof::Always);
		assert_eq!(prove_at_most(&facts, Y, X, 0), Proof::Never);
	}

	#[test]
	fn a_chain_of_bounds_gives_the_bound_between_its_ends() {
		let (a, b, c) = (LocalId(0), LocalId(1), LocalId(2));
		let mut facts = unbounded(3);
		learn_less(&mut facts, a, b);
		learn_less(&mut facts, b, c);
		assert_eq!(prove_at_most(&facts, a, c, -2), Proof::Always);
		assert_eq!(prove_at_most(&facts, a, c, -3), Proof::Unknown);
		// learned in the other order, the chain is the same
		let mut facts = unbounded(3);
		learn_less(&mut facts, b, c);
		learn_less(&mut facts, a, b);
		assert_eq!(prove_at_most(&facts, a, c, -2), Proof::Always);
	}

	#[test]
	fn a_chain_back_to_its_start_below_zero_is_never_reached() {
		let (a, b, c) = (LocalId(0), LocalId(1), LocalId(2));
		let mut facts = unbounded(3);
		learn_less(&mut facts, a, b);
		learn_less(&mut facts, b, c);
		assert!(facts.is_reached());
		learn_less(&mut facts, c, a);
		assert!(!facts.is_reached());
		let mut facts = unbounded(1);
		learn_less(&mut facts, a, a);
		assert!(!facts.is_reached());
	}

	#[test]
	fn an_interval_that_tightens_tightens_the_places_bound_to_it() {
		let (i, n, m) = (LocalId(0), LocalId(1), LocalId(2));
		let mut facts = unbounded(3);
		learn_less(&mut facts, i, n);
		learn_less(&mut facts, n, m);
		facts.learn(at_most(place(&facts, m), exact(10), 0));
		assert_eq!(facts.interval(n).map(|interval| interval.maximum), Some(9));
		assert_eq!(facts.interval(i).map(|interval| interval.maximum), Some(8));
		facts.learn(at_most(exact(0), place(&facts, i), 0));
		assert_eq!(facts.interval(m).map(|interval| interval.minimum), Some(2));
	}

	#[test]
	fn forgetting_a_place_keeps_what_a_chain_through_it_gave() {
		let (a, b, c) = (LocalId(0), LocalId(1), LocalId(2));
		let mut facts = unbounded(3);
		learn_less(&mut facts, a, b);
		learn_less(&mut facts, b, c);
		facts.forget(b);
		assert_eq!(prove_at_most(&facts, a, b, -1), Proof::Unknown);
		assert_eq!(prove_at_most(&facts, a, c, -2), Proof::Always);
	}

	#[test]
	fn a_place_plus_a_constant_is_one_side_of_a_bound() {
		let (i, n) = (LocalId(0), LocalId(1));
		let mut facts = unbounded(2);
		// i + 1 < n
		facts.learn(at_most(plus(&facts, i, 1), place(&facts, n), -1));
		assert_eq!(prove_at_most(&facts, i, n, -2), Proof::Always);
		assert_eq!(
			facts.prove(at_most(plus(&facts, i, 1), place(&facts, n), 0)),
			Proof::Always
		);
	}

	#[test]
	fn assigning_a_place_plus_a_constant_relates_the_two_places() {
		let (i, n, j) = (LocalId(0), LocalId(1), LocalId(2));
		let mut facts = unbounded(3);
		learn_less(&mut facts, i, n);
		// j = i + 1
		facts.assign(j, plus(&facts, i, 1));
		assert_eq!(prove_at_most(&facts, j, i, 1), Proof::Always);
		assert_eq!(prove_at_most(&facts, i, j, -1), Proof::Always);
		assert_eq!(prove_at_most(&facts, j, n, 0), Proof::Always);
		// a value whose addition may overflow is known by its interval only
		facts.assign(j, Side::value(between(0, 5)));
		assert_eq!(prove_at_most(&facts, j, n, 0), Proof::Unknown);
		assert_eq!(prove_at_most(&facts, i, n, -1), Proof::Always);
	}

	#[test]
	fn adding_a_constant_to_a_place_moves_its_bounds() {
		let (i, n) = (LocalId(0), LocalId(1));
		let mut facts = facts();
		learn_less(&mut facts, i, n);
		let before = facts.interval(i).unwrap();
		// i = i + 1
		facts.assign(i, plus(&facts, i, 1));
		assert_eq!(prove_at_most(&facts, i, n, 0), Proof::Always);
		assert_eq!(prove_at_most(&facts, i, n, -1), Proof::Unknown);
		assert_eq!(
			facts.interval(i),
			Some(between(before.minimum + 1, before.maximum + 1))
		);
	}

	#[test]
	fn a_join_keeps_the_larger_of_the_tightest_bounds_of_each_way() {
		let (i, n) = (LocalId(0), LocalId(1));
		let mut first = unbounded(2);
		// i == 0 and n >= 1
		first.assign(i, exact(0));
		first.learn(at_most(exact(1), place(&first, n), 0));
		let mut second = unbounded(2);
		learn_less(&mut second, i, n);
		first.join(second.clone());
		assert_eq!(prove_at_most(&first, i, n, -1), Proof::Always);
		// a way where `i` may pass `n` loses the relation
		let mut third = unbounded(2);
		third.assign(i, exact(5));
		third.assign(n, exact(5));
		second.join(third);
		assert_eq!(prove_at_most(&second, i, n, -1), Proof::Unknown);
		assert_eq!(prove_at_most(&second, i, n, 0), Proof::Always);
	}

	#[test]
	fn a_join_gives_what_the_chains_of_its_bounds_give() {
		let (u, v, w) = (LocalId(0), LocalId(1), LocalId(2));
		let mut first = Facts::new();
		for place in [u, v, w] {
			first.declare(place, between(0, 10));
		}
		let mut second = first.clone();
		// u <= v and w == 10 on one way, u == 0 and v <= w on the other: u <= w on both, and
		// neither way stores it
		first.learn(at_most(place(&first, u), place(&first, v), 0));
		first.assign(w, exact(10));
		second.assign(u, exact(0));
		second.learn(at_most(place(&second, v), place(&second, w), 0));
		first.join(second);
		assert_eq!(prove_at_most(&first, u, w, 0), Proof::Always);
	}

	#[test]
	fn a_loop_drops_a_relation_that_is_weaker_on_the_way_back() {
		let (i, n) = (LocalId(0), LocalId(1));
		let mut entry = unbounded(2);
		learn_less(&mut entry, i, n);
		let mut back = entry.clone();
		// i = i + 1
		back.assign(i, plus(&back, i, 1));
		let mut dropped = DroppedBounds::default();
		let mut exit = entry.clone();
		assert!(dropped.update(&entry, &back, &mut exit));
		let mut start = entry.clone();
		dropped.apply(&mut start);
		assert_eq!(prove_at_most(&start, i, n, 0), Proof::Unknown);
	}

	#[test]
	fn a_dropped_relation_keeps_what_a_chain_of_kept_bounds_proves() {
		let (a, b, c) = (LocalId(0), LocalId(1), LocalId(2));
		// a <= b <= c on both ways, and a − c <= −5 on entry only
		let mut back = unbounded(3);
		back.learn(at_most(place(&back, a), place(&back, b), 0));
		back.learn(at_most(place(&back, b), place(&back, c), 0));
		let mut entry = back.clone();
		entry.learn(at_most(place(&entry, a), place(&entry, c), -5));
		let mut dropped = DroppedBounds::default();
		let mut exit = entry.clone();
		assert!(dropped.update(&entry, &back, &mut exit));
		let mut start = entry.clone();
		dropped.apply(&mut start);
		assert_eq!(prove_at_most(&start, a, c, -5), Proof::Unknown);
		assert_eq!(prove_at_most(&start, a, c, 0), Proof::Always);
	}

	/// The reference: every pair of terms in a matrix, zero first, closed by all-pairs shortest
	/// paths after each operation.
	#[derive(Clone)]
	struct Dense {
		bounds: Vec<Vec<i128>>,
		ranges: Vec<Interval>,
		is_reached: bool,
	}

	impl Dense {
		fn new(ranges: &[Interval]) -> Self {
			let mut dense = Dense {
				bounds: vec![vec![0; ranges.len() + 1]; ranges.len() + 1],
				ranges: ranges.to_vec(),
				is_reached: true,
			};
			for place in 1..=ranges.len() {
				dense.forget(place);
			}
			dense
		}

		fn close(&mut self) {
			let size = self.bounds.len();
			for middle in 0..size {
				for first in 0..size {
					for last in 0..size {
						let through = self.bounds[first][middle] + self.bounds[middle][last];
						if through < self.bounds[first][last] {
							self.bounds[first][last] = through;
						}
					}
				}
			}
			if (0..size).any(|term| self.bounds[term][term] < 0) {
				self.is_reached = false;
			}
		}

		fn learn(&mut self, left: usize, right: usize, maximum: i128) {
			self.bounds[left][right] = self.bounds[left][right].min(maximum);
			self.close();
		}

		fn forget(&mut self, place: usize) {
			let range = self.ranges[place - 1];
			self.bounds[place][0] = range.maximum;
			self.bounds[0][place] = -range.minimum;
			for other in 1..self.bounds.len() {
				if other != place {
					self.bounds[place][other] = range.maximum + self.bounds[0][other];
					self.bounds[other][place] = self.bounds[other][0] - range.minimum;
				}
			}
			self.close();
		}

		fn shift(&mut self, place: usize, offset: i128) {
			for other in 0..self.bounds.len() {
				if other != place {
					self.bounds[place][other] += offset;
					self.bounds[other][place] -= offset;
				}
			}
		}

		fn join(&mut self, other: Dense) {
			if !other.is_reached {
				return;
			}
			if !self.is_reached {
				*self = other;
				return;
			}
			let says_more = |dense: &Dense, first: usize, last: usize| {
				dense.bounds[first][last] < dense.bounds[first][0] + dense.bounds[0][last]
			};
			let size = self.bounds.len();
			let mut joined = vec![vec![0; size]; size];
			for first in 0..size {
				for last in 0..size {
					let larger = self.bounds[first][last].max(other.bounds[first][last]);
					let is_pair = first != 0 && last != 0 && first != last;
					joined[first][last] = if !is_pair
						|| says_more(self, first, last)
						|| says_more(&other, first, last)
					{
						larger
					} else {
						self.bounds[first][0].max(other.bounds[first][0])
							+ self.bounds[0][last].max(other.bounds[0][last])
					};
				}
			}
			self.bounds = joined;
			self.close();
		}
	}

	/// A generator of small random numbers, seeded, so that a failure can be replayed.
	struct Random(u64);

	impl Random {
		fn below(&mut self, count: u64) -> u64 {
			self.0 ^= self.0 << 13;
			self.0 ^= self.0 >> 7;
			self.0 ^= self.0 << 17;
			self.0 % count
		}

		fn between(&mut self, minimum: i128, maximum: i128) -> i128 {
			minimum + self.below((maximum - minimum + 1) as u64) as i128
		}
	}

	/// The term `index` of the reference, zero first, as a side of the facts plus `offset`.
	fn side(facts: &Facts, index: usize, offset: i128) -> Side {
		match index {
			0 => exact(offset),
			_ => plus(facts, LocalId(index as u32 - 1), offset),
		}
	}

	/// One random learn, forget, assignment or shift, on both. A join forks two copies.
	fn step(
		random: &mut Random,
		facts: &mut Facts,
		dense: &mut Dense,
		log: &mut Vec<String>,
		may_join: bool,
	) {
		let size = dense.bounds.len();
		let place = 1 + random.below(size as u64 - 1) as usize;
		let other = random.below(size as u64) as usize;
		let constant = random.between(-6, 6);
		match random.below(if may_join { 6 } else { 5 }) {
			0 | 1 => {
				let (left_offset, right_offset) = (random.between(-2, 2), random.between(-2, 2));
				log.push(format!(
					"learn t{place} + {left_offset} − (t{other} + {right_offset}) <= {constant}"
				));
				let bound = at_most(
					side(facts, place, left_offset),
					side(facts, other, right_offset),
					constant,
				);
				facts.learn(bound);
				dense.learn(place, other, constant - left_offset + right_offset);
			}
			2 => {
				log.push(format!("forget t{place}"));
				facts.forget(LocalId(place as u32 - 1));
				dense.forget(place);
			}
			3 if other != place => {
				log.push(format!("t{place} = t{other} + {constant}"));
				facts.assign(LocalId(place as u32 - 1), side(facts, other, constant));
				dense.forget(place);
				dense.learn(place, other, constant);
				dense.learn(other, place, -constant);
			}
			3 | 4 => {
				log.push(format!("t{place} += {constant}"));
				facts.assign(LocalId(place as u32 - 1), side(facts, place, constant));
				dense.shift(place, constant);
			}
			_ => {
				log.push("fork".to_string());
				let (mut first, mut first_dense) = (facts.clone(), dense.clone());
				for _ in 0..1 + random.below(3) {
					step(random, &mut first, &mut first_dense, log, false);
				}
				log.push("other way".to_string());
				for _ in 0..1 + random.below(3) {
					step(random, facts, dense, log, false);
				}
				log.push("join".to_string());
				facts.join(first);
				dense.join(first_dense);
			}
		}
	}

	#[test]
	fn the_closed_facts_answer_like_the_dense_reference() {
		for seed in 1..=3000_u64 {
			let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
			let count = 4 + random.below(3) as usize;
			let ranges: Vec<Interval> = (0..count)
				.map(|_| {
					let minimum = random.between(-8, 4);
					between(minimum, minimum + random.between(0, 12))
				})
				.collect();
			let mut facts = Facts::new();
			for (index, range) in ranges.iter().enumerate() {
				facts.declare(LocalId(index as u32), *range);
			}
			let mut dense = Dense::new(&ranges);
			let mut log = vec![format!("ranges {ranges:?}")];
			for _ in 0..12 {
				step(&mut random, &mut facts, &mut dense, &mut log, true);
				let failure = |message: String| {
					panic!("seed {seed}: {message}\n{}", log.join("\n"));
				};
				if facts.is_reached() != dense.is_reached {
					failure(format!(
						"reached {} against {}",
						facts.is_reached(),
						dense.is_reached
					));
				}
				if !dense.is_reached {
					break;
				}
				for left in 0..=count {
					for right in 0..=count {
						let term = |index: usize| match index {
							0 => Term::Zero,
							_ => Term::Place(LocalId(index as u32 - 1)),
						};
						let expected = dense.bounds[left][right];
						let tightest = facts.tightest(term(left), term(right));
						if tightest != Some(expected) {
							failure(format!(
								"t{left} − t{right}: {tightest:?} against {expected}"
							));
						}
						let reverse = dense.bounds[right][left];
						for maximum in [expected - 1, expected, -reverse - 1] {
							let proof = facts.prove(at_most(
								side(&facts, left, 0),
								side(&facts, right, 0),
								maximum,
							));
							let wanted = if expected <= maximum {
								Proof::Always
							} else if -reverse > maximum {
								Proof::Never
							} else {
								Proof::Unknown
							};
							if proof != wanted {
								failure(format!(
									"prove t{left} − t{right} <= {maximum}: {proof:?} against {wanted:?}"
								));
							}
						}
					}
				}
			}
		}
	}
}
