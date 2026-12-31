//! The facts at one point of a body (design/checker.md, section 6): bounds between values,
//! which never change. A place names a value plus a constant, so a copy and an exact offset
//! state nothing and a write forgets nothing. The interval of each value is kept tight as the
//! bounds are learned. A bound between two values is stored as stated, and a question searches
//! the chains.

use std::cell::Cell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};
use std::rc::Rc;

use rustc_hash::FxHashMap as HashMap;

use crate::checked::{Integer, LocalId, MAXIMUM_DEPTH};
use crate::intervals::Interval;
use crate::references::References;

type ValueId = usize;

const BOOLEAN: Interval = Interval {
	minimum: Integer::ZERO,
	maximum: Integer::ONE,
};

/// A value plus a constant: what a place names, and what an expression computed exactly is.
/// It stays true when the place is written, because a value never changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Origin {
	value: ValueId,
	offset: Integer,
}

impl Origin {
	pub fn parameter_at(value: usize) -> Self {
		Self {
			value,
			offset: Integer::ZERO,
		}
	}

	/// In a signature, the index among parameters with a side and its exact offset.
	pub fn parameter(self) -> (usize, Integer) {
		(self.value, self.offset)
	}

	pub fn plus(self, constant: impl Into<Integer>) -> Self {
		Self {
			offset: self.offset + constant.into(),
			..self
		}
	}
}

/// One side of a bound: a value plus a constant, when the expression is one, and the interval
/// read with it. The interval stands alone when the facts no longer know the value: a join
/// drops a value that only one of its paths knew.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Side {
	pub interval: Interval,
	pub origin: Option<Origin>,
}

impl Side {
	/// The side of the argument in place of the parameter that this side names, plus the
	/// constant that this side adds to it.
	pub fn substitute(self, arguments: &[Side]) -> Self {
		let Some(parameter) = self.origin else {
			return self;
		};
		let Some(argument) = arguments.get(parameter.value) else {
			// A default can compute a new value locally. Only the interval
			// of such a result outlives the invocation that computed it.
			return Side::within(self.interval);
		};
		argument.plus(parameter.offset)
	}

	/// The side with a constant added to it.
	pub fn plus(self, constant: impl Into<Integer>) -> Self {
		let constant = constant.into();
		Self {
			interval: self.interval.plus(constant),
			origin: self.origin.map(|origin| origin.plus(constant)),
		}
	}

	/// A side that is no value of the facts: a literal, the result of an operation.
	pub fn within(interval: Interval) -> Self {
		Self {
			interval,
			origin: None,
		}
	}
}

/// `left − right <= maximum`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Bound {
	pub left: Side,
	pub right: Side,
	pub maximum: Integer,
}

/// What a Boolean expression says when it is true. Box the bound too so a condition
/// stays small on the stack through a chain of predicate calls.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Condition {
	Bound(Box<Bound>),
	Not(Box<Condition>),
	And(Box<Condition>, Box<Condition>),
	Or(Box<Condition>, Box<Condition>),
	/// The test covers every remaining value at these positions. A
	/// negative answer excludes them. A positive one retains the test.
	Covers(Box<Condition>, Box<Condition>),
}

/// Whether a bound or a condition holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proof {
	Always,
	Never,
	Unknown,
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
	/// A balanced test of alternative positions keeps the recursion
	/// depth logarithmic in the number of members of a union.
	pub fn any(tests: &[Condition]) -> Self {
		match tests {
			[] => Self::holds(Side::within(Interval::exact(0))),
			[only] => only.clone(),
			_ => {
				let (first, last) = tests.split_at(tests.len() / 2);
				Self::Or(Box::new(Self::any(first)), Box::new(Self::any(last)))
			}
		}
	}

	pub fn covers(self, positions: &[Condition]) -> Self {
		if positions.is_empty() {
			return self;
		}
		let covered = Self::any(positions);
		if self == covered {
			return self;
		}
		Self::Covers(Box::new(self), Box::new(covered))
	}

	/// How many tests and combinations the condition holds, those of the predicates that it
	/// calls included: never less than the depth that the facts walk.
	pub fn size(&self) -> usize {
		match self {
			Self::Bound(_) => 1,
			Self::Not(condition) => 1 + condition.size(),
			Self::And(left, right) | Self::Or(left, right) | Self::Covers(left, right) => {
				1 + left.size() + right.size()
			}
		}
	}

	/// A condition of a signature, with the sides of the arguments in place of its parameters.
	/// A signature declares its parameters before anything else, so the value of its integer
	/// or Boolean parameter number `n` is the value `n` of its facts: `arguments` follows that
	/// order.
	pub fn substitute(&self, arguments: &[Side]) -> Self {
		let replace = |condition: &Condition| Box::new(condition.substitute(arguments));
		match self {
			Self::Bound(bound) => Self::at_most(
				bound.left.substitute(arguments),
				bound.right.substitute(arguments),
				bound.maximum,
			),
			Self::Not(condition) => Self::Not(replace(condition)),
			Self::And(left, right) => Self::And(replace(left), replace(right)),
			Self::Or(left, right) => Self::Or(replace(left), replace(right)),
			Self::Covers(test, positions) => Self::Covers(replace(test), replace(positions)),
		}
	}

	/// `left − right <= maximum`.
	pub fn at_most(left: Side, right: Side, maximum: impl Into<Integer>) -> Self {
		let maximum = maximum.into();
		Condition::Bound(Box::new(Bound {
			left,
			right,
			maximum,
		}))
	}

	/// A Boolean is true: it is 1. This says nothing of the result of a call, which is no value
	/// of the facts, and never holds for the literal `false`.
	pub fn holds(boolean: Side) -> Self {
		Condition::at_most(Side::within(Interval::exact(0)), boolean, -1)
	}

	/// `left == right`: two bounds.
	pub fn equal(left: Side, right: Side) -> Self {
		Condition::And(
			Box::new(Condition::at_most(left, right, 0)),
			Box::new(Condition::at_most(right, left, 0)),
		)
	}
}

#[derive(Clone, Copy)]
struct Place {
	/// A finite set of alternatives. A join can keep holes between positions.
	positions: bool,
	/// The range of its type: what a loop leaves of an end that it drops.
	range: Interval,
	origin: Origin,
}

/// A table in the order of its keys, which a search reads without the values. The paths of a
/// body copy it often and change it little. The number of a value grows along a path, so a new
/// entry goes near the end.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Table<Key, Value> {
	keys: Vec<Key>,
	values: Vec<Value>,
}

impl<Key, Value> Default for Table<Key, Value> {
	fn default() -> Self {
		Self {
			keys: Vec::new(),
			values: Vec::new(),
		}
	}
}

impl<Key: Copy + Ord, Value: Copy> Table<Key, Value> {
	fn get(&self, key: Key) -> Option<Value> {
		Some(self.values[self.keys.binary_search(&key).ok()?])
	}

	fn contains(&self, key: Key) -> bool {
		self.keys.binary_search(&key).is_ok()
	}

	fn set(&mut self, key: Key, value: Value) {
		match self.keys.binary_search(&key) {
			Ok(place) => self.values[place] = value,
			Err(place) => {
				self.keys.insert(place, key);
				self.values.insert(place, value);
			}
		}
	}

	/// The table after changes in the order of their keys. `None` removes an entry.
	fn changed(&self, changes: &[(Key, Option<Value>)]) -> Self {
		let mut changed = Self {
			keys: Vec::with_capacity(self.keys.len() + changes.len()),
			values: Vec::with_capacity(self.keys.len() + changes.len()),
		};
		let mut start = 0;
		for &(key, value) in changes {
			let (Ok(end) | Err(end)) = self.keys.binary_search(&key);
			changed.keys.extend(&self.keys[start..end]);
			changed.values.extend(&self.values[start..end]);
			if let Some(value) = value {
				changed.keys.push(key);
				changed.values.push(value);
			}
			start = end + usize::from(self.keys.get(end) == Some(&key));
		}
		changed.keys.extend(&self.keys[start..]);
		changed.values.extend(&self.values[start..]);
		changed
	}

	/// The entries of both tables, in the order of their keys.
	fn merged<'a>(
		&'a self,
		other: &'a Self,
	) -> impl Iterator<Item = (Key, Option<Value>, Option<Value>)> + 'a {
		let mut places = [(self, 0), (other, 0)];
		std::iter::from_fn(move || {
			let next = places
				.iter()
				.filter_map(|&(table, place)| table.keys.get(place));
			let key = *next.min()?;
			let [first, second] = places.each_mut().map(|(table, place)| {
				let is_next = table.keys.get(*place) == Some(&key);
				let value = is_next.then(|| table.values[*place]);
				*place += usize::from(is_next);
				value
			});
			Some((key, first, second))
		})
	}
}

impl<Key, Value> FromIterator<(Key, Value)> for Table<Key, Value> {
	/// The entries come in the order of their keys.
	fn from_iter<Entries: IntoIterator<Item = (Key, Value)>>(entries: Entries) -> Self {
		let (keys, values) = entries.into_iter().unzip();
		Self { keys, values }
	}
}

/// The stated bounds, ordered by the value that a search starts from: `(a, b)` holds the
/// tightest `k` stated for `a − b <= k`, or for `b − a <= k` in the index that reads backward.
type Edges = Table<(ValueId, ValueId), Integer>;

impl Edges {
	fn from(&self, source: ValueId) -> impl Iterator<Item = (ValueId, Integer)> + '_ {
		let (Ok(start) | Err(start)) = self.keys.binary_search(&(source, 0));
		let keys = self.keys[start..]
			.iter()
			.map_while(move |&(known, target)| (known == source).then_some(target));
		keys.zip(self.values[start..].iter().copied())
	}

	/// The shortest chain from `source` to each value that its chains reach, itself included.
	/// The search visits first the value of the smallest distance plus `rest`, which the
	/// intervals give, and which no bound lowers: so the first visit of a value has its shortest
	/// chain. A value is visited again if a shorter one reaches it, in code never reached, where
	/// the intervals can be those of a contradiction. With an `end`, only the chain to this value
	/// counts, and only below a limit.
	fn chains(
		&self,
		source: ValueId,
		rest: impl Fn(ValueId) -> Integer,
		end: Option<(ValueId, Integer)>,
	) -> Chains {
		let mut shortest = Chains::default();
		let mut pending = BinaryHeap::new();
		let mut next = Some((source, Integer::ZERO));
		while let Some((value, distance)) = next {
			let known = shortest.get(&value);
			if known.is_none_or(|&known| distance < known) {
				shortest.insert(value, distance);
				if end.is_some_and(|(end, _)| end == value) {
					break;
				}
				for (target, weight) in self.from(value) {
					let distance = distance + weight;
					let total = distance + rest(target);
					if end.is_none_or(|(_, limit)| total < limit)
						&& shortest.get(&target).is_none_or(|&known| distance < known)
					{
						pending.push(Reverse((total, target, distance)));
					}
				}
			}
			next = (pending.pop()).map(|Reverse((_, target, distance))| (target, distance));
		}
		shortest
	}
}

/// The distance from one value to those that its chains reach.
type Chains = HashMap<ValueId, Integer>;

/// A remembered test (design/checker.md, section 5.9): a Boolean value that is 1 exactly when
/// its condition holds. Both are about values, so this never becomes false.
struct Test {
	condition: Condition,
	/// The size of the condition plus the weights of the tests whose values it reads: following
	/// the test walks at most this many levels, and copies the facts at each one. The facts
	/// remember no test heavier than `MAXIMUM_DEPTH`, the limit that a call of a predicate
	/// counts its condition in.
	weight: usize,
}

/// The remembered tests of a path, by their value and by their condition. The condition of a
/// key has a value plus a constant or a literal on each side, without the interval read.
#[derive(Clone, Default)]
struct Tests {
	by_value: HashMap<ValueId, Rc<Test>>,
	by_condition: HashMap<Rc<Condition>, ValueId>,
}

#[derive(Clone)]
pub struct Facts {
	pub references: References,
	/// The number of the next value. Every path of a body draws from the same sequence, so two
	/// paths that meet never give one number to two values.
	next: Rc<Cell<ValueId>>,
	/// These tables are shared by the copies of the facts until one of them changes a table.
	places: Rc<Vec<Option<Place>>>,
	intervals: Rc<Table<ValueId, Interval>>,
	forward: Rc<Edges>,
	backward: Rc<Edges>,
	/// Shared by the copies of the facts until one of them remembers a test.
	tests: Rc<Tests>,
	/// Finite sets of pinned values for which a join can preserve holes.
	member_values: Rc<HashMap<Origin, Rc<[Integer]>>>,
	/// The locals whose tasks nothing can have cancelled.
	fresh: Rc<BTreeSet<LocalId>>,
	is_reached: bool,
}

impl Facts {
	pub fn new() -> Self {
		Self::empty(Rc::default())
	}

	fn empty(next: Rc<Cell<ValueId>>) -> Self {
		Self {
			next,
			places: Rc::default(),
			references: References::default(),
			intervals: Rc::default(),
			forward: Rc::default(),
			backward: Rc::default(),
			tests: Rc::default(),
			member_values: Rc::default(),
			fresh: Rc::default(),
			is_reached: true,
		}
	}

	fn has_value(&self, value: ValueId) -> bool {
		self.intervals.contains(value)
	}

	fn interval_value(&self, value: ValueId) -> Interval {
		self.intervals.get(value).expect("a known value")
	}

	fn set_interval(&mut self, value: ValueId, interval: Interval) {
		if self.intervals.get(value) != Some(interval) {
			Rc::make_mut(&mut self.intervals).set(value, interval);
		}
	}

	/// What a closure can know. Its body has its own places, but a value
	/// never changes, so all that is known of the values around it holds.
	pub(crate) fn enclosed(&self) -> Self {
		if !self.is_reached {
			return Self::empty(self.next.clone());
		}
		Self {
			places: Rc::default(),
			references: References::default(),
			..self.clone()
		}
	}

	/// Give a capture the value that it had when the closure was created.
	pub(crate) fn adopt(&mut self, capture: LocalId, outer: &Self, source: LocalId) {
		if let Some(place) = outer.place(source)
			&& self.has_value(place.origin.value)
		{
			self.name(capture, place);
		}
	}

	pub fn is_fresh(&self, local: LocalId) -> bool {
		self.fresh.contains(&local)
	}

	pub fn set_fresh(&mut self, local: LocalId, is_fresh: bool) {
		if self.is_fresh(local) == is_fresh {
			return;
		}
		let fresh = Rc::make_mut(&mut self.fresh);
		if is_fresh {
			fresh.insert(local);
		} else {
			fresh.remove(&local);
		}
	}

	pub fn is_reached(&self) -> bool {
		self.is_reached
	}

	pub fn never_reached(&mut self) {
		self.is_reached = false;
	}

	fn fresh(&mut self, interval: Interval) -> Origin {
		let value = self.next.get();
		self.next.set(value + 1);
		self.set_interval(value, interval);
		Origin {
			value,
			offset: Integer::ZERO,
		}
	}

	/// A new value known by its interval: the value of a call that guarantees something of it.
	pub fn new_value(&mut self, interval: Interval) -> Side {
		Side {
			interval,
			origin: Some(self.fresh(interval)),
		}
	}

	/// A payload first read in a short-circuited operand belongs to its
	/// source even on the path that skipped the read. Keep its original
	/// interval there. A later test can then constrain the same value.
	pub fn include_payload(&mut self, source: Origin, payload: Side) {
		if self.has_value(source.value)
			&& let Some(origin) = payload.origin
			&& !self.has_value(origin.value)
		{
			debug_assert_eq!(origin.offset, Integer::ZERO);
			self.set_interval(origin.value, payload.interval);
		}
	}

	/// The Boolean value that is 1 exactly when the condition holds: the one remembered for an
	/// equal condition, or a new value in `0..=1`. A condition that is not remembered gives a
	/// side without value.
	pub fn test(&mut self, condition: &Condition) -> Side {
		match self.remember(condition) {
			Some(value) => Side {
				interval: self.interval_value(value),
				origin: Some(Origin {
					value,
					offset: Integer::ZERO,
				}),
			},
			None => Side::within(BOOLEAN),
		}
	}

	fn remember(&mut self, condition: &Condition) -> Option<ValueId> {
		let mut weight = 0;
		let key = self.key(condition, &mut weight)?;
		if weight > MAXIMUM_DEPTH {
			return None;
		}
		if let Some(&value) = self.tests.by_condition.get(&key) {
			return Some(value);
		}
		let value = self.fresh(BOOLEAN).value;
		let tests = Rc::make_mut(&mut self.tests);
		tests.by_condition.insert(Rc::new(key), value);
		let condition = condition.clone();
		tests
			.by_value
			.insert(value, Rc::new(Test { condition, weight }));
		Some(value)
	}

	/// The condition as remembered tests compare it, adding its weight to `weight`. Two
	/// conditions are equal when they have the same shape and, side by side, the same value plus
	/// the same constant, or the same literal. `None` for a side that is neither, the result of
	/// an operation or of a call, and once the weight passes `MAXIMUM_DEPTH`.
	fn key(&self, condition: &Condition, weight: &mut usize) -> Option<Condition> {
		*weight += 1;
		if *weight > MAXIMUM_DEPTH {
			return None;
		}
		let mut key = |condition: &Condition| Some(Box::new(self.key(condition, weight)?));
		Some(match condition {
			Condition::Bound(bound) => {
				let left = self.term(bound.left, weight)?;
				Condition::at_most(left, self.term(bound.right, weight)?, bound.maximum)
			}
			Condition::Not(condition) => Condition::Not(key(condition)?),
			Condition::And(left, right) => Condition::And(key(left)?, key(right)?),
			Condition::Or(left, right) => Condition::Or(key(left)?, key(right)?),
			Condition::Covers(test, positions) => Condition::Covers(key(test)?, key(positions)?),
		})
	}

	/// A side of a key: the interval of a value is left out.
	fn term(&self, side: Side, weight: &mut usize) -> Option<Side> {
		let side = self.resolve(side);
		let Some(origin) = side.origin else {
			let is_literal = side.interval.minimum == side.interval.maximum;
			return is_literal.then_some(side);
		};
		*weight += self
			.tests
			.by_value
			.get(&origin.value)
			.map_or(0, |test| test.weight);
		Some(Side {
			interval: Interval::exact(0),
			..side
		})
	}

	fn origin(&mut self, side: Side) -> Origin {
		self.resolve(side)
			.origin
			.unwrap_or_else(|| self.fresh(side.interval))
	}

	/// A field can be read for the first time on one side of a short circuit.
	pub fn include_field(&mut self, place: LocalId, initial: Side, positions: bool) {
		if self.place(place).is_none()
			&& let Some(origin) = initial.origin
		{
			if !self.has_value(origin.value) {
				self.set_interval(origin.value, initial.interval);
			}
			self.declare(place, initial.interval, initial, positions);
		}
	}

	/// A module value read for the first time on one side of a short circuit has any value of
	/// its range on the other side.
	pub fn include_module(&mut self, place: LocalId, read: &Self) {
		let Some(named) = read.place(place).filter(|_| self.place(place).is_none()) else {
			return;
		};
		let Origin { value, offset } = named.origin;
		if offset == Integer::ZERO && !self.has_value(value) {
			self.set_interval(value, named.range);
			self.name(place, named);
		} else {
			self.declare(
				place,
				named.range,
				Side::within(named.range),
				named.positions,
			);
		}
	}

	pub fn declare(&mut self, place: LocalId, range: Interval, initial: Side, positions: bool) {
		let origin = self.origin(initial);
		self.name(
			place,
			Place {
				range,
				origin,
				positions,
			},
		);
	}

	fn name(&mut self, place: LocalId, named: Place) {
		let index = place.0 as usize;
		let places = Rc::make_mut(&mut self.places);
		if places.len() <= index {
			places.resize(index + 1, None);
		}
		places[index] = Some(named);
	}

	fn place(&self, place: LocalId) -> Option<Place> {
		*self.places.get(place.0 as usize)?
	}

	fn interval_of(&self, origin: Origin) -> Interval {
		self.interval_value(origin.value).plus(origin.offset)
	}

	pub fn read(&self, place: LocalId) -> Option<Side> {
		let origin = self.place(place)?.origin;
		Some(Side {
			interval: self.interval_of(origin),
			origin: Some(origin),
		})
	}

	/// A write: the place names the value of the side, or a new value with its interval.
	/// Nothing is forgotten of the value it named.
	pub fn assign(&mut self, place: LocalId, side: Side) {
		if let Some(current) = self.place(place) {
			let origin = self.origin(side);
			self.name(place, Place { origin, ..current });
		}
	}

	/// The side with the interval that the facts give it now, or its interval alone when they no
	/// longer know its value.
	pub fn resolve(&self, side: Side) -> Side {
		match side.origin {
			Some(origin) if self.has_value(origin.value) => Side {
				interval: self.interval_of(origin),
				..side
			},
			_ => Side::within(side.interval),
		}
	}

	/// Express an output of a default argument in terms of values already
	/// bound by the caller. Only an exact difference survives this boundary.
	pub(crate) fn relative_to(&self, side: Side, inputs: &[Side]) -> Side {
		let mut output = self.resolve(side);
		output.origin = output.origin.and_then(|to| {
			inputs.iter().enumerate().find_map(|(i, input)| {
				let from = self.resolve(*input).origin?;
				let delta = self.between(to, from);
				(delta == -self.between(from, to)).then(|| Origin::parameter_at(i).plus(delta))
			})
		});
		output
	}

	/// The bound between two known values that their intervals give, through zero.
	fn through_zero(&self, left: ValueId, right: ValueId) -> Option<Integer> {
		Some(self.intervals.get(left)?.maximum - self.intervals.get(right)?.minimum)
	}

	/// The shortest chain between two values, when it is below the limit. The intervals tell
	/// the least that a chain adds between a value and the end.
	fn chain(&self, left: ValueId, right: ValueId, limit: Integer) -> Option<Integer> {
		let end = self.interval_value(right);
		let rest = |value| {
			let interval = self.interval_value(value);
			(interval.minimum - end.minimum).max(interval.maximum - end.maximum)
		};
		if rest(left) >= limit {
			return None;
		}
		let chains = self.forward.chains(left, rest, Some((right, limit)));
		chains.get(&right).copied()
	}

	fn between_values(&self, left: ValueId, right: ValueId) -> Integer {
		let through_zero = self.through_zero(left, right).expect("two known values");
		(self.chain(left, right, through_zero)).unwrap_or(through_zero)
	}

	fn between(&self, left: Origin, right: Origin) -> Integer {
		self.between_values(left.value, right.value) + left.offset - right.offset
	}

	/// Whether the facts prove a bound between two resolved sides.
	fn holds(&self, bound: Bound) -> bool {
		let Bound {
			left,
			right,
			maximum,
		} = bound;
		if left.interval.maximum - right.interval.minimum <= maximum {
			return true;
		}
		let (Some(left), Some(right)) = (left.origin, right.origin) else {
			return false;
		};
		let limit = maximum - left.offset + right.offset + 1;
		self.chain(left.value, right.value, limit).is_some()
	}

	pub fn prove(&self, bound: Bound) -> Proof {
		let bound = Bound {
			left: self.resolve(bound.left),
			right: self.resolve(bound.right),
			..bound
		};
		if self.holds(bound) {
			Proof::Always
		} else if self.holds(bound.negation()) {
			Proof::Never
		} else {
			Proof::Unknown
		}
	}

	/// States `left − right <= maximum` between values plus their constants. Only information
	/// that the intervals do not give is stored.
	fn state(&mut self, bounds: &[(Origin, Origin, Integer)]) {
		let mut changes = BTreeMap::new();
		for &(left, right, maximum) in bounds {
			let pair = (left.value, right.value);
			let maximum = maximum - left.offset + right.offset;
			if left.value != right.value
				&& Some(maximum) < self.through_zero(left.value, right.value)
				&& self.forward.get(pair).is_none_or(|known| maximum < known)
				&& changes
					.get(&pair)
					.is_none_or(|&known| Some(maximum) < known)
			{
				changes.insert(pair, Some(maximum));
			}
		}
		self.change(changes.into_iter().collect());
	}

	/// Changes the stated bounds, in the order of their pairs.
	fn change(&mut self, mut changes: Vec<((ValueId, ValueId), Option<Integer>)>) {
		if changes.is_empty() {
			return;
		}
		self.forward = Rc::new(self.forward.changed(&changes));
		for ((left, right), _) in &mut changes {
			std::mem::swap(left, right);
		}
		changes.sort_unstable_by_key(|&(pair, _)| pair);
		self.backward = Rc::new(self.backward.changed(&changes));
	}

	/// A bound that the facts already prove states nothing, and one that they refute leaves
	/// the code never reached.
	pub fn learn(&mut self, bound: Bound) {
		match self.prove(bound) {
			Proof::Always => return,
			Proof::Never => return self.never_reached(),
			Proof::Unknown => {}
		}
		self.learn_unknown(bound);
	}

	fn learn_unknown(&mut self, bound: Bound) {
		let left = self.resolve(bound.left);
		let right = self.resolve(bound.right);
		if let (Some(a), Some(b)) = (left.origin, right.origin) {
			self.state(&[(a, b, bound.maximum)]);
		}
		if let Some(a) = left.origin {
			self.tighten(
				a.value,
				Interval {
					maximum: right.interval.maximum + bound.maximum - a.offset,
					..self.interval_value(a.value)
				},
			);
		}
		if let Some(b) = right.origin {
			self.tighten(
				b.value,
				Interval {
					minimum: left.interval.minimum - bound.maximum - b.offset,
					..self.interval_value(b.value)
				},
			);
		}
	}

	/// For a − b <= k, a higher minimum of a raises that of b, and
	/// a lower maximum of b lowers that of a.
	fn tighten(&mut self, value: ValueId, interval: Interval) {
		let mut pending = VecDeque::new();
		let mut next = Some((value, interval));
		while let Some((value, limit)) = next {
			let old = self.interval_value(value);
			let minimum = old.minimum.max(limit.minimum);
			let maximum = old.maximum.min(limit.maximum);
			if minimum > maximum {
				self.never_reached();
				return;
			}
			if minimum > old.minimum {
				for (other, weight) in self.forward.from(value) {
					pending.push_back((
						other,
						Interval {
							minimum: minimum - weight,
							..self.interval_value(other)
						},
					));
				}
			}
			if maximum < old.maximum {
				for (other, weight) in self.backward.from(value) {
					pending.push_back((
						other,
						Interval {
							maximum: maximum + weight,
							..self.interval_value(other)
						},
					));
				}
			}
			self.set_interval(value, Interval { minimum, maximum });
			next = pending.pop_front();
		}
	}

	fn places(&self) -> impl Iterator<Item = (LocalId, Place)> + '_ {
		self.places
			.iter()
			.enumerate()
			.filter_map(|(index, place)| Some((LocalId(index as u32), (*place)?)))
	}

	/// The places that both facts know: two paths can hold different sets of locals.
	fn common_places<'a>(
		&'a self,
		other: &'a Self,
	) -> impl Iterator<Item = (LocalId, Place, Place)> + 'a {
		self.places()
			.filter_map(|(place, first)| Some((place, first, other.place(place)?)))
	}

	/// The places that name each value.
	fn names(&self) -> HashMap<ValueId, Vec<LocalId>> {
		let mut names: HashMap<_, Vec<_>> = HashMap::default();
		for (place, named) in self.places() {
			names.entry(named.origin.value).or_default().push(place);
		}
		names
	}

	/// The chains from the value of `place` and to it: one search in each direction.
	fn reach(&self, place: LocalId) -> Reach {
		let origin = self.place(place).unwrap().origin;
		let minimum = |value| self.interval_value(value).minimum;
		let maximum = |value| -self.interval_value(value).maximum;
		Reach {
			place,
			origin,
			after: self.forward.chains(origin.value, minimum, None),
			before: self.backward.chains(origin.value, maximum, None),
		}
	}

	/// The tightest bound between the value of a place and the value of each other place of
	/// `others`, in their order: the pair `(place, other)`, then the pair `(other, place)`.
	fn differences(&self, reach: &Reach, others: &[LocalId]) -> Vec<(Pair, Difference)> {
		let bound = |left: Origin, right: Origin, chain: Option<&Integer>| {
			let through_zero =
				self.interval_value(left.value).maximum - self.interval_value(right.value).minimum;
			let maximum = chain.map_or(through_zero, |&chain| chain.min(through_zero));
			Difference {
				maximum: maximum + left.offset - right.offset,
				linked: chain.is_some(),
			}
		};
		let (place, origin) = (reach.place, reach.origin);
		let pairs = others.iter().filter(|&&other| other != place);
		pairs
			.flat_map(|&other| {
				let target = self.place(other).unwrap().origin;
				let after = reach.after.get(&target.value);
				let before = reach.before.get(&target.value);
				[
					((place, other), bound(origin, target, after)),
					((other, place), bound(target, origin, before)),
				]
			})
			.collect()
	}

	/// The value can be the payload of an optional, without a place of its own.
	pub fn track_members(&mut self, side: Side, values: impl Iterator<Item = Integer>) {
		if let Some(origin) = side.origin
			&& !self.member_values.contains_key(&origin)
		{
			Rc::make_mut(&mut self.member_values).insert(origin, values.collect());
		}
	}

	/// An earlier negative comparison excludes a member if this
	/// alternative is selected, even if it could also have been `none`.
	pub fn excluded_members(&self, position: Condition, payload: Side) -> Vec<Integer> {
		let Some(numbers) = payload
			.origin
			.and_then(|origin| self.member_values.get(&origin))
		else {
			return Vec::new();
		};
		numbers
			.iter()
			.copied()
			.filter(|&number| {
				let test = Condition::And(
					Box::new(position.clone()),
					Box::new(payload.at_position(number)),
				);
				self.decision(&test) == Some(false)
			})
			.collect()
	}

	pub fn recover_members(&mut self, position: Condition, payload: Side) {
		for number in self.excluded_members(position, payload) {
			self.keep(&payload.at_position(number), 0);
		}
	}

	fn excludes(&self, origin: Origin, position: Integer) -> bool {
		let side = Side {
			interval: self.interval_of(origin),
			origin: Some(origin),
		};
		!side.interval.contains(Interval::exact(position))
			|| self.decision(&side.at_position(position)) == Some(false)
	}

	pub fn join(&mut self, other: Facts) {
		if self.is_reached != other.is_reached {
			if other.is_reached {
				*self = other;
			}
			return;
		}

		let mut joined = Self::empty(self.next.clone());
		joined.is_reached = self.is_reached;
		joined.references = self.references.join(&other.references);
		joined.fresh = self.fresh.clone();
		if !self.fresh.is_subset(&other.fresh) {
			Rc::make_mut(&mut joined.fresh).retain(|&local| other.is_fresh(local));
		}
		// Shared values survive even if neither path still names them.
		if Rc::ptr_eq(&self.intervals, &other.intervals) {
			joined.intervals = self.intervals.clone();
		} else {
			let intervals = (self.intervals.merged(&other.intervals))
				.filter_map(|(value, first, second)| Some((value, first?.hull(second?))));
			joined.intervals = Rc::new(intervals.collect());
		}
		// A test remembered before the split has a value that both paths know, and a test is
		// remembered with a new value.
		joined.tests = self.tests.clone();
		if (joined.tests.by_value.keys()).any(|&value| !joined.has_value(value)) {
			let tests = Rc::make_mut(&mut joined.tests);
			let intervals = &joined.intervals;
			(tests.by_value).retain(|&value, _| intervals.contains(value));
			(tests.by_condition).retain(|_, &mut value| intervals.contains(value));
		}
		// Enumeration values can be arbitrarily far apart. Consult only
		// actual members between the ends, never every integer in the hull.
		joined.member_values = self.member_values.clone();
		for (&origin, numbers) in self.member_values.iter() {
			if !joined.has_value(origin.value) {
				continue;
			}
			let interval = joined.interval_of(origin);
			let side = Side {
				interval,
				origin: Some(origin),
			};
			for &number in numbers.iter() {
				if interval.minimum < number
					&& number < interval.maximum
					&& self.excludes(origin, number)
					&& other.excludes(origin, number)
				{
					joined.keep(&side.at_position(number), 0);
				}
			}
		}
		let mut rewritten = Vec::new();
		for (place, first, second) in self.common_places(&other) {
			let origin = if first.origin == second.origin {
				first.origin
			} else {
				rewritten.push(place);
				joined.fresh(
					self.interval_of(first.origin)
						.hull(other.interval_of(second.origin)),
				)
			};
			joined.name(place, Place { origin, ..first });
			if first.positions {
				let side = joined.read(place).unwrap();
				// The hull can include a position neither way allows, for example
				// the middle of three alternatives after testing the two ends.
				for position in side.interval.minimum.as_i128() + 1..side.interval.maximum.as_i128()
				{
					if self.excludes(first.origin, position.into())
						&& other.excludes(second.origin, position.into())
					{
						joined.keep(&side.at_position(position), 0);
					}
				}
			}
		}

		joined.join_bounds(self, &other);
		if !rewritten.is_empty() {
			joined.join_rewritten(self, &other, &rewritten);
		}
		*self = joined;
	}

	/// Keeps the bounds that both paths prove. The hulls of the intervals are already tight.
	fn join_bounds(&mut self, first: &Self, second: &Self) {
		let mut changes = Vec::new();
		for (pair, stated, other) in first.forward.merged(&second.forward) {
			let (left, right) = pair;
			let kept = self.through_zero(left, right).and_then(|through_zero| {
				let maximum = match stated {
					Some(maximum) if stated == other => maximum,
					_ => {
						(first.between_values(left, right)).max(second.between_values(left, right))
					}
				};
				(maximum < through_zero).then_some(maximum)
			});
			if kept != stated {
				changes.push((pair, kept));
			}
		}
		self.forward = first.forward.clone();
		self.backward = first.backward.clone();
		self.change(changes);
	}

	/// Binds the new values of the rewritten places to what each path knew of them.
	fn join_rewritten(&mut self, first: &Self, second: &Self, rewritten: &[LocalId]) {
		let names = [first.names(), second.names()];
		for &place in rewritten {
			// The two values that the place named come first, where both paths know them: on
			// its own path the place is that value, and a chain through it gives most of what
			// the place knew.
			let new = self.place(place).unwrap().origin;
			let reaches = [first.reach(place), second.reach(place)];
			let [one, other] = reaches.each_ref().map(|reach| reach.origin);
			for (old, path, named) in [(one, second, other), (other, first, one)] {
				if self.has_value(old.value) {
					let (above, below) = (path.between(named, old), path.between(old, named));
					self.state(&[
						(new, old, above.max(Integer::ZERO)),
						(old, new, below.max(Integer::ZERO)),
					]);
				}
			}
			// Then each other place that a chain links on one path at least, for what the
			// joined facts do not prove yet.
			let mut places = Vec::new();
			for (reach, names) in reaches.iter().zip(&names) {
				let values = reach.after.keys().chain(reach.before.keys());
				let named = values.filter_map(|value| names.get(value)).flatten();
				places.extend(named.filter(|&&other| self.place(other).is_some()));
			}
			places.sort_unstable();
			places.dedup();
			let known = self.differences(&self.reach(place), &places);
			let firsts = first.differences(&reaches[0], &places);
			let seconds = second.differences(&reaches[1], &places);
			let mut bounds = Vec::new();
			for (((pair, first), (_, second)), (_, known)) in
				firsts.into_iter().zip(seconds).zip(known)
			{
				let maximum = first.maximum.max(second.maximum);
				if (first.linked || second.linked) && maximum < known.maximum {
					let left = self.place(pair.0).unwrap().origin;
					let right = self.place(pair.1).unwrap().origin;
					bounds.push((left, right, maximum));
				}
			}
			self.state(&bounds);
		}
	}

	/// A condition holds exactly when its false outcome is never reached.
	pub fn prove_condition(&self, condition: &Condition) -> Proof {
		if !self.is_reached {
			return self.revived().prove_condition(condition);
		}
		let (when_true, when_false) = self.outcomes(condition);
		if !when_false.is_reached() {
			Proof::Always
		} else if !when_true.is_reached() {
			Proof::Never
		} else {
			Proof::Unknown
		}
	}

	/// The facts when the condition is true and when it is false, in one visit of its tree.
	pub fn outcomes(&self, condition: &Condition) -> (Facts, Facts) {
		match condition {
			Condition::Bound(bound) => self.bound_outcomes(**bound),
			Condition::Not(condition) => {
				let (when_true, when_false) = self.outcomes(condition);
				(when_false, when_true)
			}
			Condition::Covers(test, positions) => {
				let (when_true, when_false) = self.outcomes(test);
				(when_true, when_false.outcomes(positions).1)
			}
			// the right side runs when the left side is true; either side may make it false, and
			// that join remembers the test
			Condition::And(left, right) => self.decided(condition).unwrap_or_else(|| {
				let (left_true, mut when_false) = self.outcomes(left);
				let (when_true, right_false) = left_true.outcomes(right);
				when_false.join(right_false);
				when_false.keep(condition, 0);
				(when_true, when_false)
			}),
			Condition::Or(left, right) => self.decided(condition).unwrap_or_else(|| {
				let (mut when_true, left_false) = self.outcomes(left);
				let (right_true, when_false) = left_false.outcomes(right);
				when_true.join(right_true);
				when_true.keep(condition, 1);
				(when_true, when_false)
			}),
		}
	}

	/// Whether the condition can be true. Unlike `outcomes`, a conjunction never joins the ways
	/// to be false: a union asks this for each of its alternatives at each read.
	pub fn may_hold(&self, condition: &Condition) -> bool {
		if !self.is_reached {
			return self.revived().may_hold(condition);
		}
		self.when_true(condition).is_reached
	}

	/// Whether the value can be this number: a union asks this for each of its alternatives at each
	/// read. The bounds between the values already narrow each interval as far as they can, so only
	/// a test says more: one that remembers this question, or one of which the value is the answer.
	pub fn may_equal(&self, side: Side, number: Integer) -> bool {
		let question = side.at_position(number);
		let side = self.resolve(side);
		let answers_test = |origin: Origin| self.tests.by_value.contains_key(&origin.value);
		if !self.is_reached
			|| side.origin.is_some_and(answers_test)
			|| self.decision(&question).is_some()
		{
			return self.may_hold(&question);
		}
		let is_inside = side.interval.contains(Interval::exact(number));
		debug_assert_eq!(is_inside, self.may_hold(&question));
		is_inside
	}

	/// Whether the value can be in the range. An earlier test can leave a hole between the two
	/// ends that the facts know, like `n < 0 or n > 9`: supposing the value in this hole
	/// contradicts the answer of that test. Several tests can each leave out a part of the range,
	/// like `n != 3 and n != 4`: they are read again as long as one of them narrows the value.
	pub fn may_be_in(&self, side: Side, range: Interval) -> bool {
		if !self.is_reached {
			return self.revived().may_be_in(side, range);
		}
		let [start, end] =
			[range.minimum, range.maximum].map(|end| Side::within(Interval::exact(end)));
		let mut inside = self
			.when_true(&Condition::at_most(side, end, 0))
			.when_true(&Condition::at_most(start, side, 0));
		let mut tests: Vec<_> = self.tests.by_value.iter().collect();
		tests.sort_unstable_by_key(|&(value, _)| value);
		loop {
			let before = inside.resolve(side).interval;
			for (value, test) in &tests {
				let answer = inside.interval_value(**value);
				if inside.is_reached && answer.minimum == answer.maximum {
					inside = inside.recall(&test.condition, answer.minimum == 1);
				}
			}
			if !inside.is_reached || inside.resolve(side).interval == before {
				return inside.is_reached;
			}
		}
	}

	/// What the answer of an earlier test says with the facts learned since. When `a and b` is
	/// false and `a` is now certain, `b` is false.
	fn recall(&self, condition: &Condition, answer: bool) -> Facts {
		let (left, right, both) = match condition {
			Condition::Bound(_) => {
				let (when_true, when_false) = self.outcomes(condition);
				return if answer { when_true } else { when_false };
			}
			Condition::Not(condition) => return self.recall(condition, !answer),
			Condition::Covers(test, _) => return self.recall(test, answer),
			Condition::And(left, right) => (left, right, true),
			Condition::Or(left, right) => (left, right, false),
		};
		if answer == both {
			return self.recall(left, answer).recall(right, answer);
		}
		let leaves_it_open = if both { Proof::Always } else { Proof::Never };
		if self.prove_condition(left) == leaves_it_open {
			self.recall(right, answer)
		} else if self.prove_condition(right) == leaves_it_open {
			self.recall(left, answer)
		} else {
			self.clone()
		}
	}

	/// Dead code is still checked, and its constants still go through IR validation.
	fn revived(&self) -> Facts {
		let mut facts = self.clone();
		facts.is_reached = true;
		facts
	}

	fn when_true(&self, condition: &Condition) -> Facts {
		match condition {
			Condition::And(left, right) => match self.decided(condition) {
				Some((when_true, _)) => when_true,
				None => self.when_true(left).when_true(right),
			},
			_ => self.outcomes(condition).0,
		}
	}

	/// The outcomes of a condition that an equal remembered test decides: the facts already hold
	/// the outcome reached, and the other one is never reached.
	fn decision(&self, condition: &Condition) -> Option<bool> {
		if self.tests.by_condition.is_empty() {
			return None;
		}
		let key = self.key(condition, &mut 0)?;
		let &value = self.tests.by_condition.get(&key)?;
		let interval = self.interval_value(value);
		(interval.minimum == interval.maximum).then_some(interval.minimum == 1)
	}

	fn decided(&self, condition: &Condition) -> Option<(Facts, Facts)> {
		let holds = self.decision(condition)?;
		let mut never = self.clone();
		never.never_reached();
		Some(if holds {
			(self.clone(), never)
		} else {
			(never, self.clone())
		})
	}

	/// An outcome that is a join remembers the condition, with the value that it has there.
	fn keep(&mut self, condition: &Condition, value: i128) {
		if self.is_reached
			&& let Some(test) = self.remember(condition)
		{
			self.tighten(test, Interval::exact(value));
		}
	}

	/// The facts with the bound learned, and with its negation learned. When one of them newly
	/// fixes the value of a remembered test at 1 or at 0, it starts from the outcome of the
	/// condition of that test, read once for both while the test is still open: fixed, it would
	/// decide its own condition. Only the first side that is such a test is followed, so a test
	/// costs one visit of its condition, which its weight bounds.
	fn bound_outcomes(&self, bound: Bound) -> (Facts, Facts) {
		let bounds = [bound, bound.negation()];
		let mut outcomes = bounds.map(|bound| {
			let mut facts = self.clone();
			facts.learn(bound);
			facts
		});
		for side in [bound.left, bound.right] {
			let Some(origin) = side.origin else {
				continue;
			};
			let value = origin.value;
			let Some(test) = self.tests.by_value.get(&value) else {
				continue;
			};
			let before = self.interval_value(value);
			let fixed = outcomes.each_ref().map(|facts| {
				let after = facts.interval_value(value);
				let is_new = before.minimum < before.maximum && after.minimum == after.maximum;
				(facts.is_reached && is_new).then_some(after.minimum == 1)
			});
			if fixed.iter().all(Option::is_none) {
				continue;
			}
			let (when_true, when_false) = self.outcomes(&test.condition);
			let mut followed = [Some(when_false), Some(when_true)];
			for ((outcome, bound), fixed) in outcomes.iter_mut().zip(bounds).zip(fixed) {
				if let Some(facts) = fixed.and_then(|holds| followed[usize::from(holds)].take()) {
					*outcome = facts;
					outcome.learn(bound);
				}
			}
			break;
		}
		let [when_true, when_false] = outcomes;
		(when_true, when_false)
	}
}

type Pair = (LocalId, LocalId);

/// The value that a place names, with the chains from it and to it.
struct Reach {
	place: LocalId,
	origin: Origin,
	after: Chains,
	before: Chains,
}

struct Difference {
	maximum: Integer,
	linked: bool,
}

/// What the rehearsals of a loop found so far (section 6.5). It names places: the values of a
/// rehearsal do not survive it.
#[derive(Default)]
pub struct LoopFacts {
	references: References,
	/// The locals whose tasks a way back can have cancelled.
	received: BTreeSet<LocalId>,
	/// The places that a way back rewrites: each names a new value at the start.
	rewritten: BTreeSet<LocalId>,
	/// The rewritten places whose lower end a way back weakens, then those for the upper end:
	/// the range of the type is left.
	lower: BTreeSet<LocalId>,
	upper: BTreeSet<LocalId>,
	/// The pairs that a chain links at the entrance or on a way back: the start states the
	/// bound that the entrance gives for each one.
	candidates: BTreeSet<Pair>,
	/// The candidates whose bound a way back weakens.
	dropped: BTreeSet<Pair>,
}

impl LoopFacts {
	/// Makes the facts at the entrance of the loop those of its start. Every bound of the
	/// entrance is read before any value is replaced.
	pub fn apply(&mut self, start: &mut Facts) {
		start.references.apply(&self.references);
		for &local in &self.received {
			start.set_fresh(local, false);
		}
		let places: Vec<LocalId> = start.places().map(|(place, _)| place).collect();
		let mut kept = BTreeMap::new();
		for &place in &self.rewritten {
			if start.place(place).is_none() {
				continue;
			}
			for (pair, bound) in start.differences(&start.reach(place), &places) {
				if bound.linked {
					self.candidates.insert(pair);
				}
				if self.candidates.contains(&pair) && !self.dropped.contains(&pair) {
					kept.insert(pair, bound.maximum);
				}
			}
		}
		for &place in &self.rewritten {
			if let Some(current) = start.place(place) {
				let mut interval = start.interval_of(current.origin);
				if self.lower.contains(&place) {
					interval.minimum = current.range.minimum;
				}
				if self.upper.contains(&place) {
					interval.maximum = current.range.maximum;
				}
				start.assign(place, Side::within(interval));
			}
		}
		for ((left, right), maximum) in kept {
			start.learn(Bound {
				left: start.read(left).unwrap(),
				right: start.read(right).unwrap(),
				maximum,
			});
		}
	}

	/// Compares the ways back with the start, and says whether the next rehearsal starts with
	/// other facts: a place newly rewritten, a new candidate, an end or a bound dropped.
	pub fn update(&mut self, start: &Facts, back: &Facts) -> bool {
		if !back.is_reached {
			return false;
		}
		let places: Vec<LocalId> = start.common_places(back).map(|(place, ..)| place).collect();
		let mut changed = start
			.references
			.update(&back.references, &mut self.references);
		for &local in start.fresh.difference(&back.fresh) {
			changed |= self.received.insert(local);
		}
		for (place, first, last) in start.common_places(back) {
			if first.origin != last.origin {
				changed |= self.rewritten.insert(place);
			}
			if !self.rewritten.contains(&place) {
				continue;
			}
			let first = start.interval_of(first.origin);
			let last = back.interval_of(last.origin);
			if last.minimum < first.minimum {
				changed |= self.lower.insert(place);
			}
			if last.maximum > first.maximum {
				changed |= self.upper.insert(place);
			}
			let firsts = start.differences(&start.reach(place), &places);
			let lasts = back.differences(&back.reach(place), &places);
			for ((pair, first), (_, last)) in firsts.into_iter().zip(lasts) {
				if first.linked || last.linked {
					changed |= self.candidates.insert(pair);
				}
				if self.candidates.contains(&pair) && last.maximum > first.maximum {
					changed |= self.dropped.insert(pair);
				}
			}
		}
		changed
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	impl Facts {
		fn interval(&self, place: LocalId) -> Option<Interval> {
			Some(self.read(place)?.interval)
		}

		fn tightest(&self, left: Side, right: Side) -> Integer {
			match (left.origin, right.origin) {
				(Some(a), Some(b)) => self.between(a, b),
				_ => left.interval.maximum - right.interval.minimum,
			}
		}

		fn parameter(&mut self, place: LocalId, range: Interval) {
			self.declare(place, range, Side::within(range), false);
		}

		/// A write of a value known by the type of the place only.
		fn forget(&mut self, place: LocalId) {
			let range = self.place(place).unwrap().range;
			self.assign(place, Side::within(range));
		}
	}

	const X: LocalId = LocalId(0);
	const Y: LocalId = LocalId(1);

	fn between(minimum: i128, maximum: i128) -> Interval {
		Interval {
			minimum: minimum.into(),
			maximum: maximum.into(),
		}
	}

	/// `x` in 0..10 and `y` in −5..5.
	fn facts() -> Facts {
		let mut facts = Facts::new();
		facts.parameter(X, between(0, 10));
		facts.parameter(Y, between(-5, 5));
		facts
	}

	/// The place plus `offset`, read now.
	fn plus(facts: &Facts, place: LocalId, offset: i128) -> Side {
		let interval = facts.interval(place).unwrap();
		Side {
			interval: interval.plus(offset),
			origin: Some(facts.place(place).unwrap().origin.plus(offset)),
		}
	}

	fn place(facts: &Facts, place: LocalId) -> Side {
		plus(facts, place, 0)
	}

	fn exact(value: i128) -> Side {
		Side::within(Interval::exact(value))
	}

	fn at_most(left: Side, right: Side, maximum: i128) -> Bound {
		Bound {
			left,
			right,
			maximum: maximum.into(),
		}
	}

	#[test]
	fn substitution_adds_offsets_to_both_values_and_intervals() {
		let parameters = facts();
		let clause = Condition::at_most(plus(&parameters, X, 2), plus(&parameters, Y, -1), -1);
		let caller = facts();
		let arguments = [plus(&caller, Y, 3), Side::within(between(5, 9))];
		assert_eq!(
			clause.substitute(&arguments),
			Condition::at_most(plus(&caller, Y, 5), Side::within(between(4, 8)), -1)
		);
	}

	/// Places 0 to `count − 1`, each of any `Integer` of the native target.
	fn unbounded(count: u32) -> Facts {
		let mut facts = Facts::new();
		for index in 0..count {
			facts.parameter(LocalId(index), between(-(1 << 63), (1 << 63) - 1));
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
	fn a_side_read_before_a_write_still_compares_the_old_value() {
		let mut facts = facts();
		let x = place(&facts, X);
		facts.assign(X, exact(5));
		facts.learn(at_most(exact(7), x, -1));
		assert_eq!(facts.prove(at_most(x, exact(8), -1)), Proof::Never);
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
	}

	#[test]
	fn a_join_holds_both_ways_and_ignores_a_way_never_reached() {
		let mut first = facts();
		let mut second = first.clone();
		first.assign(X, exact(2));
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
		assert!(facts.forward.keys.is_empty());
		learn_less(&mut facts, X, Y);
		assert_eq!(facts.forward.keys.len(), 1);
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
		assert_eq!(
			facts.interval(n).map(|interval| interval.maximum),
			Some(9.into())
		);
		assert_eq!(
			facts.interval(i).map(|interval| interval.maximum),
			Some(8.into())
		);
		facts.learn(at_most(exact(0), place(&facts, i), 0));
		assert_eq!(
			facts.interval(m).map(|interval| interval.minimum),
			Some(2.into())
		);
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
		facts.assign(j, Side::within(between(0, 5)));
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
		assert_eq!(facts.interval(i), Some(before.plus(1)));
	}

	#[test]
	fn a_join_keeps_the_larger_of_the_tightest_bounds_of_each_way() {
		let (i, n) = (LocalId(0), LocalId(1));
		let mut first = unbounded(2);
		// i == 0 and n >= 1
		let mut second = first.clone();
		let mut third = first.clone();
		first.assign(i, exact(0));
		first.learn(at_most(exact(1), place(&first, n), 0));

		learn_less(&mut second, i, n);
		first.join(second.clone());
		assert_eq!(prove_at_most(&first, i, n, -1), Proof::Always);
		// a way where `i` may pass `n` loses the relation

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
			first.parameter(place, between(0, 10));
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
		let mut dropped = LoopFacts::default();

		assert!(dropped.update(&entry, &back));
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
		back.forget(a);
		back.learn(at_most(place(&back, a), place(&back, b), 0));
		let mut dropped = LoopFacts::default();

		assert!(dropped.update(&entry, &back));
		let mut start = entry.clone();
		dropped.apply(&mut start);
		assert_eq!(prove_at_most(&start, a, c, -5), Proof::Unknown);
		assert_eq!(prove_at_most(&start, a, c, 0), Proof::Always);
	}

	#[test]
	fn copies_and_offsets_share_a_value_without_stating_a_bound() {
		let mut facts = unbounded(3);
		let source = place(&facts, X);
		facts.assign(Y, source);
		facts.assign(LocalId(2), plus(&facts, Y, 3));
		facts.assign(Y, plus(&facts, Y, 1));
		assert_eq!(
			place(&facts, Y).origin,
			Some(source.origin.unwrap().plus(1))
		);
		assert_eq!(prove_at_most(&facts, LocalId(2), Y, 2), Proof::Always);
		assert!(facts.forward.keys.is_empty());
		assert_eq!(facts.intervals.keys.len(), 3);
	}

	#[test]
	fn a_write_leaves_the_old_value_and_its_copies_bound_to_the_limit() {
		let (index, limit, copy) = (X, Y, LocalId(2));
		let mut facts = unbounded(3);
		learn_less(&mut facts, index, limit);
		let old = place(&facts, index);
		facts.assign(copy, plus(&facts, index, 1));
		facts.assign(index, exact(5));
		assert_eq!(
			facts.prove(at_most(old, place(&facts, limit), -1)),
			Proof::Always
		);
		assert_eq!(prove_at_most(&facts, copy, limit, 0), Proof::Always);
		assert_eq!(prove_at_most(&facts, index, limit, 0), Proof::Unknown);
	}

	#[test]
	fn a_search_revisits_a_value_reached_later_by_a_shorter_chain() {
		let (middle, last) = (LocalId(2), LocalId(3));
		let mut facts = unbounded(4);
		learn_less(&mut facts, X, Y);
		learn_less(&mut facts, Y, last);
		learn_less(&mut facts, X, middle);
		learn_less(&mut facts, middle, Y);
		assert_eq!(prove_at_most(&facts, X, last, -3), Proof::Always);
		assert_eq!(facts.forward.keys.len(), 4);
	}

	#[test]
	fn a_join_keeps_identical_origins_and_replaces_different_offsets() {
		let mut first = facts();
		let other = first.clone();
		let before = place(&first, X).origin.unwrap();
		first.assign(X, plus(&first, X, 1));
		let unchanged = place(&first, Y);
		first.join(other);
		assert_eq!(place(&first, Y), unchanged);
		assert_ne!(place(&first, X).origin.unwrap().value, before.value);
		assert_eq!(first.interval(X), Some(between(0, 11)));
	}

	#[test]
	fn a_join_keeps_matching_statements_and_searches_when_they_differ() {
		let middle = LocalId(2);
		let mut first = unbounded(3);
		learn_less(&mut first, X, middle);
		let mut second = first.clone();
		learn_less(&mut first, middle, Y);
		learn_less(&mut second, X, Y);
		first.join(second);
		assert_eq!(prove_at_most(&first, X, middle, -1), Proof::Always);
		assert_eq!(prove_at_most(&first, X, Y, -1), Proof::Always);
		assert_eq!(prove_at_most(&first, X, Y, -2), Proof::Unknown);
	}

	#[test]
	fn a_join_links_two_new_values_when_one_path_has_a_chain() {
		let middle = LocalId(2);
		let mut first = unbounded(3);
		let mut second = first.clone();
		learn_less(&mut first, X, middle);
		learn_less(&mut first, middle, Y);
		second.assign(X, exact(1));
		second.assign(Y, exact(3));
		second.assign(middle, exact(20));
		first.join(second);
		assert_eq!(prove_at_most(&first, X, Y, -2), Proof::Always);
	}

	#[test]
	fn a_join_drops_private_values_and_invents_no_relation_between_literals() {
		let mut first = facts();
		let mut second = first.clone();
		first.assign(X, exact(1));
		first.assign(Y, exact(1));
		second.assign(X, exact(2));
		second.assign(Y, exact(2));
		let one = place(&first, X);
		let two = place(&second, X);
		assert_ne!(one.origin, two.origin);
		first.join(second);
		for side in [one, two] {
			assert!(!first.has_value(side.origin.unwrap().value));
		}
		assert_eq!(first.interval(X), Some(between(1, 2)));
		assert_eq!(first.interval(Y), Some(between(1, 2)));
		assert_eq!(prove_at_most(&first, X, Y, 0), Proof::Unknown);
		assert_eq!(prove_at_most(&first, Y, X, 0), Proof::Unknown);
	}

	#[test]
	fn a_loop_keeps_an_entrance_bound_when_only_the_way_back_links_the_places() {
		let mut entry = unbounded(2);
		entry.assign(X, exact(0));
		entry.learn(at_most(exact(0), place(&entry, Y), 0));
		let mut back = entry.clone();
		learn_less(&mut back, X, Y);
		back.assign(X, plus(&back, X, 1));
		let mut dropped = LoopFacts::default();
		assert!(dropped.update(&entry, &back));
		let mut start = entry.clone();
		dropped.apply(&mut start);
		assert_ne!(place(&start, X).origin, place(&entry, X).origin);
		assert_eq!(place(&start, Y).origin, place(&entry, Y).origin);
		assert_eq!(prove_at_most(&start, X, Y, 0), Proof::Always);
		assert_eq!(prove_at_most(&start, X, Y, -1), Proof::Unknown);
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
			self.bounds[place][0] = range.maximum.as_i128();
			self.bounds[0][place] = -range.minimum.as_i128();
			for other in 1..self.bounds.len() {
				if other != place {
					self.bounds[place][other] = range.maximum.as_i128() + self.bounds[0][other];
					self.bounds[other][place] = self.bounds[other][0] - range.minimum.as_i128();
				}
			}
			self.close();
		}

		fn join(&mut self, other: Dense) {
			if !other.is_reached {
				return;
			}
			if !self.is_reached {
				*self = other;
				return;
			}
			for (row, second) in self.bounds.iter_mut().zip(other.bounds) {
				for (bound, other) in row.iter_mut().zip(second) {
					*bound = (*bound).max(other);
				}
			}
		}

		fn assign(&mut self, place: usize, source: usize, offset: i128) {
			for other in 0..self.bounds.len() {
				if other != place {
					self.bounds[place][other] = self.bounds[source][other] + offset;
					self.bounds[other][place] = self.bounds[other][source] - offset;
				}
			}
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

	fn stated_pairs(facts: &Facts) -> Vec<(usize, usize)> {
		let mut pairs = Vec::new();
		for (left, first) in facts.places() {
			for (right, second) in facts.places() {
				let values = (first.origin.value, second.origin.value);
				if values.0 == values.1 || facts.forward.contains(values) {
					pairs.push((left.0 as usize + 1, right.0 as usize + 1));
				}
			}
		}
		pairs
	}

	/// One random learn, forget, assignment or shift, on both. A join forks two copies.
	fn step(
		random: &mut Random,
		facts: &mut Facts,
		dense: &mut Dense,
		log: &mut Vec<String>,
		mode: Comparison,
	) {
		let size = dense.bounds.len();
		let place = 1 + random.below(size as u64 - 1) as usize;
		let other = random.below(size as u64) as usize;
		let constant = random.between(-6, 6);
		match random.below(if mode == Comparison::Exact { 5 } else { 6 }) {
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
				dense.assign(place, other, constant);
			}
			3 | 4 => {
				log.push(format!("t{place} += {constant}"));
				facts.assign(LocalId(place as u32 - 1), side(facts, place, constant));
				dense.assign(place, place, constant);
			}
			_ => {
				log.push("fork".to_string());
				let (mut first, mut first_dense) = (facts.clone(), dense.clone());
				for _ in 0..1 + random.below(3) {
					step(random, &mut first, &mut first_dense, log, Comparison::Exact);
				}
				log.push("other way".to_string());
				for _ in 0..1 + random.below(3) {
					step(random, facts, dense, log, Comparison::Exact);
				}
				log.push("join".to_string());
				let mut stated = BTreeSet::new();
				if mode == Comparison::Direct {
					for path in [&first, &*facts] {
						if path.is_reached() {
							stated.extend(stated_pairs(path));
						}
					}
				}
				facts.join(first);
				dense.join(first_dense);
				if mode == Comparison::Direct && dense.is_reached {
					// Start the next comparison from identical facts. The soundness
					// run keeps the full dense history for the same sequence.
					for (left, row) in dense.bounds.iter_mut().enumerate() {
						for (right, bound) in row.iter_mut().enumerate() {
							let actual =
								facts.tightest(side(facts, left, 0), side(facts, right, 0));
							if stated.contains(&(left, right)) {
								assert_eq!(
									actual,
									*bound,
									"t{left} - t{right}\n{}",
									log.join("\n")
								);
							}
							*bound = i128::try_from(actual).unwrap();
						}
					}
				}
			}
		}
	}

	#[test]
	fn without_joins_every_answer_matches_the_dense_reference() {
		compare_with_dense(Comparison::Exact);
	}

	#[test]
	fn joins_never_prove_more_than_the_dense_reference() {
		compare_with_dense(Comparison::Sound);
	}

	#[test]
	fn each_join_preserves_every_directly_stated_pair() {
		compare_with_dense(Comparison::Direct);
	}

	#[derive(PartialEq, Eq, Clone, Copy)]
	enum Comparison {
		Exact,
		Sound,
		Direct,
	}

	fn compare_with_dense(mode: Comparison) {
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
				facts.parameter(LocalId(index as u32), *range);
			}
			let mut dense = Dense::new(&ranges);
			let mut log = vec![format!("seed {seed}, ranges {ranges:?}")];
			for _ in 0..12 {
				step(&mut random, &mut facts, &mut dense, &mut log, mode);
				let failure = |message: String| {
					panic!("{message}\n{}", log.join("\n"));
				};
				if facts.is_reached() != dense.is_reached
					&& (mode != Comparison::Sound || dense.is_reached)
				{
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
						let expected = dense.bounds[left][right];
						let tightest =
							facts.tightest(side(&facts, left, 0), side(&facts, right, 0));
						if tightest < expected
							|| (mode != Comparison::Sound && tightest != expected)
						{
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
							if proof != wanted
								&& (mode != Comparison::Sound || proof != Proof::Unknown)
							{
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

	/// `if value > best { best = value }` for each of `count` values: `best` is rewritten by
	/// every join.
	fn running_maximum(count: u32) -> Facts {
		let mut facts = Facts::new();
		for index in 0..count {
			facts.parameter(LocalId(index), between(0, 100));
		}
		let best = LocalId(count);
		facts.declare(best, between(0, 100), place(&facts, LocalId(0)), false);
		for index in 1..count {
			let value = place(&facts, LocalId(index));
			let condition = Condition::at_most(place(&facts, best), value, -1);
			let (mut when_true, when_false) = facts.outcomes(&condition);
			when_true.assign(best, value);
			when_true.join(when_false);
			facts = when_true;
		}
		facts
	}

	#[test]
	fn a_place_rewritten_by_every_join_states_a_few_bounds_each_time() {
		let count = 200;
		let facts = running_maximum(count);
		let best = place(&facts, LocalId(count));
		for index in 0..count {
			let value = place(&facts, LocalId(index));
			assert_eq!(facts.prove(at_most(value, best, 0)), Proof::Always);
		}
		// the closed set held a bound for each earlier value: 20,000 here
		let stated = facts.forward.keys.len();
		assert!(stated <= 2 * count as usize, "{stated} bounds stated");
	}

	#[test]
	fn a_join_binds_the_new_value_to_the_values_that_the_place_named() {
		let (i, n) = (LocalId(0), LocalId(1));
		let mut stays = unbounded(2);
		learn_less(&mut stays, i, n);
		let before = place(&stays, i);
		let mut moves = stays.clone();
		moves.assign(i, plus(&moves, i, 1));
		moves.join(stays);
		// `i` is its old value or one more, so the bound of the old value still bounds it
		let after = place(&moves, i);
		assert_eq!(moves.prove(at_most(before, after, 0)), Proof::Always);
		assert_eq!(moves.prove(at_most(after, before, 1)), Proof::Always);
		assert_eq!(prove_at_most(&moves, i, n, 0), Proof::Always);
		assert_eq!(prove_at_most(&moves, i, n, -1), Proof::Unknown);
		// nothing is stated between `i` and `n`: the chain through the old value gives it
		assert_eq!(moves.forward.keys.len(), 3);
	}

	/// `place < limit`.
	fn below(facts: &Facts, place: LocalId, limit: i128) -> Condition {
		Condition::at_most(plus(facts, place, 0), exact(limit), -1)
	}

	#[test]
	fn an_equal_condition_gives_the_same_test_and_another_condition_another() {
		let mut facts = facts();
		let first = facts.test(&below(&facts, X, 5));
		let x = place(&facts, X);
		// the same value read again, with another interval
		let narrowed = Side {
			interval: between(0, 7),
			..x
		};
		let same = Condition::at_most(narrowed, exact(5), -1);
		assert_eq!(facts.test(&same).origin, first.origin);
		assert_eq!(first.interval, between(0, 1));
		for other in [
			below(&facts, X, 6),
			below(&facts, Y, 5),
			Condition::at_most(plus(&facts, X, 1), exact(5), -1),
			Condition::Not(Box::new(below(&facts, X, 5))),
		] {
			let test = facts.test(&other);
			assert!(test.origin.is_some());
			assert_ne!(test.origin, first.origin);
		}
	}

	#[test]
	fn a_side_without_value_is_not_remembered() {
		let mut facts = facts();
		let product = Side::within(between(0, 20));
		let condition = Condition::at_most(product, exact(5), -1);
		assert_eq!(facts.test(&condition), Side::within(between(0, 1)));
		assert!(facts.tests.by_value.is_empty());
	}

	#[test]
	fn a_test_fixed_by_a_bound_gives_its_condition() {
		let mut facts = facts();
		let small = facts.test(&below(&facts, X, 5));
		let (when_true, when_false) = facts.outcomes(&Condition::holds(small));
		assert_eq!(when_true.interval(X), Some(between(0, 4)));
		assert_eq!(when_false.interval(X), Some(between(5, 10)));
	}

	#[test]
	fn a_join_keeps_the_tests_of_before_the_split_and_a_value_fixed_on_both_paths() {
		let mut facts = facts();
		let small = facts.test(&below(&facts, X, 5));
		let value = small.origin.unwrap().value;
		let (mut when_true, when_false) = facts.outcomes(&Condition::holds(small));
		let mut later = when_true.clone();
		let late = later.test(&below(&later, Y, 0));
		when_true.join(when_false.clone());
		assert_eq!(when_true.interval_value(value), between(0, 1));
		assert!(when_true.tests.by_value.contains_key(&value));
		// fixed on both paths, it stays fixed; a test of one path only is gone
		let fixed = later.clone();
		later.join(fixed);
		assert_eq!(later.interval_value(value), Interval::exact(1));
		let mut joined = later.clone();
		joined.join(when_false);
		assert!(
			!joined
				.tests
				.by_value
				.contains_key(&late.origin.unwrap().value)
		);
		assert_eq!(joined.tests.by_value.len(), 1);
	}

	#[test]
	fn the_join_outcome_of_an_or_remembers_it() {
		let facts = facts();
		let either = Condition::Or(Box::new(below(&facts, X, 2)), Box::new(below(&facts, Y, 0)));
		let (when_true, _) = facts.outcomes(&either);
		let (_, never) = when_true.outcomes(&either);
		assert!(!never.is_reached());
		assert_eq!(when_true.interval(X), Some(between(0, 10)));
	}

	#[test]
	fn a_test_heavier_than_the_limit_is_not_remembered() {
		let mut facts = facts();
		let mut previous = facts.test(&below(&facts, X, 5));
		while previous.origin.is_some() {
			let condition = Condition::And(
				Box::new(Condition::holds(previous)),
				Box::new(below(&facts, Y, 0)),
			);
			previous = facts.test(&condition);
		}
		// the first test weighs 1, and each next one 3 more: the size of its condition
		assert_eq!(facts.tests.by_value.len(), (MAXIMUM_DEPTH - 1) / 3 + 1);
		assert!(
			facts
				.tests
				.by_value
				.values()
				.all(|test| test.weight <= MAXIMUM_DEPTH)
		);
	}

	#[test]
	fn learning_what_a_chain_already_gives_states_nothing() {
		let (a, b, c) = (LocalId(0), LocalId(1), LocalId(2));
		let mut facts = unbounded(3);
		learn_less(&mut facts, a, b);
		learn_less(&mut facts, b, c);
		let stated = facts.forward.clone();
		facts.learn(at_most(place(&facts, a), place(&facts, c), -1));
		assert_eq!(facts.forward, stated);
	}
}
