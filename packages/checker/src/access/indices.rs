//! The declared effect uses the written index. Alias checks use its
//! position after counting negative indices from the end. Keep the two
//! identities together, independent of the temporary holding the operand.

use super::{Base, Selection, Term};
use crate::check::Checker;
use crate::checked::{Expression, ExpressionKind, Index, Integer, LocalId, Type, VariadicItem};
use crate::facts::Side;
use crate::intervals::Interval;
use crate::scopes::Body;
use crate::tables::{different_keys, same_literal};
use crate::values::Value;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct IndexFacts {
	pub(super) written: Option<Selection>,
	key: Option<Box<Expression>>,
	pub(super) first: Option<Side>,
	pub(super) last: Option<Side>,
}

pub(crate) fn before(a: Side, b: Side) -> bool {
	a.interval.maximum < b.interval.minimum
		|| matches!((a.origin, b.origin), (Some(x), Some(y))
			if x.parameter().0 == y.parameter().0 && x.parameter().1 < y.parameter().1)
}

impl IndexFacts {
	/// The executable operand of a map write is a slot number. Its
	/// effect is expressed in terms of the key supplied by the caller.
	pub(crate) fn map_key(body: &Body, key: Index) -> Self {
		Self {
			written: Some(key.written(body)),
			key: Some(Box::new(key.operand)),
			..key.facts
		}
	}

	/// The same index in the next iteration can have a new symbolic value.
	/// Its range settles with the facts of the loop that it comes from.
	pub(crate) fn widen(&mut self, other: &Self) {
		let join = |a: Side, b: Side| Side {
			interval: a.interval.hull(b.interval),
			origin: a.origin.filter(|_| a.origin == b.origin),
		};
		self.first = self.first.zip(other.first).map(|(a, b)| join(a, b));
		self.last = self.last.zip(other.last).map(|(a, b)| join(a, b));
		if self.written != other.written {
			self.written = Some(Selection::every());
		}
	}

	/// Origins only identify values within the body that created them.
	pub(crate) fn forget_origins(&mut self) {
		for side in [&mut self.first, &mut self.last].into_iter().flatten() {
			side.origin = None;
		}
	}

	/// The element that a pool received between two moments. A signature has no name for it.
	pub(crate) fn added(first: Integer, last: Integer) -> Self {
		let moment = Side::within(Interval {
			minimum: first,
			maximum: last,
		});
		Self {
			written: Some(Selection::every()),
			..Self::at(moment)
		}
	}

	/// What is known of an element of a pool that nothing tells from the others.
	pub(crate) fn any() -> Self {
		Self {
			written: Some(Selection::every()),
			..Self::default()
		}
	}

	pub(crate) fn at(position: Side) -> Self {
		Self {
			first: Some(position),
			last: Some(position),
			written: None,
			key: None,
		}
	}

	pub(crate) fn selected(body: &Body, index: &Value, length: Side) -> Self {
		let position = normalize(index.side(), Some(length));
		Self {
			written: Some(
				Term::of(body, &index.expression).map_or_else(Selection::every, Selection::One),
			),
			first: position,
			last: position,
			key: None,
		}
	}
}

impl Index {
	/// The key that selects an entry of a table.
	pub(crate) fn keyed(key: &Value) -> Box<Self> {
		let facts = if matches!(key.value_type(), Type::Integer(_)) {
			IndexFacts::at(key.side())
		} else {
			IndexFacts::default()
		};
		Box::new(Self {
			operand: key.expression.clone(),
			facts,
		})
	}

	pub(crate) fn same_entry(&self, other: &Self) -> bool {
		!different_keys(self.key(), other.key()) && self.overlaps(other)
	}

	pub(crate) fn key(&self) -> &Expression {
		self.facts.key.as_deref().unwrap_or(&self.operand)
	}

	pub(super) fn written(&self, body: &Body) -> Selection {
		self.facts.written.clone().unwrap_or_else(|| {
			Term::of(body, &self.operand).map_or_else(Selection::every, Selection::One)
		})
	}

	/// The same index for another `body`, which numbers its locals otherwise.
	pub(crate) fn detach(
		&mut self,
		body: &Body,
		alias: LocalId,
		names: impl Fn(LocalId) -> Option<LocalId>,
	) {
		let key = self.key();
		if same_literal(key, key) {
			return;
		}
		let name = match key.kind {
			ExpressionKind::Local(local) => names(local),
			_ => None,
		};
		self.operand.kind = ExpressionKind::Local(name.unwrap_or(alias));
		self.facts.key = None;
		let written = name.and_then(|_| Term::of(body, &self.operand));
		let written = written.or_else(|| Checker::symbolic(body, self.position()?));
		self.facts.written = Some(written.map_or_else(Selection::every, Selection::One));
	}

	/// Any index that this expression can compute.
	pub(crate) fn repeated(&mut self) {
		if !same_literal(self.key(), self.key()) {
			self.facts = IndexFacts::any();
		}
	}

	pub(crate) fn position(&self) -> Option<Side> {
		if self.facts.first.is_some() && self.facts.first == self.facts.last {
			return self.facts.first;
		}
		match self.operand.kind {
			ExpressionKind::Integer(n) if n >= 0 => Some(Side::within(Interval::exact(n))),
			_ => None,
		}
	}

	pub(crate) fn overlaps(&self, other: &Self) -> bool {
		let earlier = |a: &Self, b: &Self| {
			let last = a.facts.last.or_else(|| a.position());
			let first = b.facts.first.or_else(|| b.position());
			last.zip(first).is_some_and(|(a, b)| before(a, b))
		};
		!earlier(self, other) && !earlier(other, self)
	}

	pub(crate) fn shift(&mut self, offset: Option<Integer>) {
		if let (Some(position), Some(offset)) = (self.position(), offset) {
			self.facts = IndexFacts::at(position.plus(offset));
		} else {
			self.facts = IndexFacts::default();
		}
	}
}

fn normalize(value: Side, length: Option<Side>) -> Option<Side> {
	if value.interval.minimum >= 0 {
		return Some(value);
	}
	let length = length?;
	if value.interval.maximum >= 0 {
		return None;
	}
	if value.interval.minimum == value.interval.maximum {
		return Some(length.plus(value.interval.minimum));
	}
	if length.interval.minimum == length.interval.maximum {
		return Some(value.plus(length.interval.minimum));
	}
	Some(Side::within(Interval {
		minimum: length.interval.minimum + value.interval.minimum,
		maximum: length.interval.maximum + value.interval.maximum,
	}))
}

impl Term {
	fn bound(&self, values: &[Value]) -> Option<Side> {
		let value = match self.base {
			Base::Zero => Side::within(Interval::exact(0)),
			Base::Parameter(i) | Base::Count(i) => values.get(i)?.side(),
			Base::Key(_) => return None,
		};
		Some(value.plus(self.offset))
	}

	fn in_caller(&self, body: &Body, values: &[Value]) -> Option<Self> {
		match self.base {
			Base::Zero | Base::Key(_) => Some(self.clone()),
			Base::Parameter(i) => {
				let value = values.get(i)?;
				let mut term = Term::of(body, &value.expression)
					.or_else(|| Checker::symbolic(body, value.side()))?;
				term.offset += self.offset;
				Some(term)
			}
			Base::Count(_) => Checker::symbolic(body, self.bound(values)?),
		}
	}
}

impl Selection {
	/// Translate an index in the gathered array to the input that
	/// supplied it. The lengths and the written index can both be ranges.
	/// Never use a negative offset here, as it would count from the end
	/// of the individual spread a second time.
	pub(super) fn on_input(
		&self,
		body: &Body,
		values: &[Value],
		length: Side,
		input: &VariadicItem,
	) -> Option<Selection> {
		let facts = self.at_call(body, values, Some(length));
		let first = facts.first.map(|p| p.interval.minimum);
		let last = facts.last.map(|p| p.interval.maximum);
		if first.is_some_and(|x| x >= input.end.maximum)
			|| last.is_some_and(|x| x < input.start.minimum)
		{
			return None;
		}
		if !input.spread
			|| *self == Self::every()
			|| input.start == Interval::exact(0) && input.end == length.interval
		{
			return Some(self.clone());
		}
		let term = |offset| Term {
			base: Base::Zero,
			offset,
		};
		let start = first.map(|x| term((x - input.start.maximum).max(Integer::ZERO)));
		let end = last.map(|x| term(x - input.start.minimum));
		Some(
			if let (Some(a), Some(b)) = (&start, &end)
				&& a == b
			{
				Self::One(a.clone())
			} else {
				Self::Range {
					start,
					end,
					inclusive: true,
				}
			},
		)
	}

	pub(super) fn written_start(&self, values: &[Value]) -> Option<Side> {
		match self {
			Self::One(term)
			| Self::Range {
				start: Some(term), ..
			} => term.bound(values),
			_ => None,
		}
	}

	pub(super) fn at_call(
		&self,
		body: &Body,
		values: &[Value],
		length: Option<Side>,
	) -> IndexFacts {
		let position = |term: &Term| {
			let bound = term.bound(values)?;
			if matches!(term.base, Base::Count(_)) {
				Some(bound)
			} else {
				normalize(bound, length)
			}
		};
		let written = |term: &Term| term.in_caller(body, values);
		match self {
			Self::One(term) => {
				let selected = position(term);
				IndexFacts {
					first: selected,
					last: selected,
					key: None,
					written: Some(written(term).map_or_else(Self::every, Self::One)),
				}
			}
			Self::Range {
				start,
				end,
				inclusive,
			} => IndexFacts {
				key: None,
				first: start.as_ref().and_then(position),
				last: end.as_ref().and_then(position).map(|bound| {
					if *inclusive {
						bound
					} else {
						bound.plus(-Integer::ONE)
					}
				}),
				written: Some(Self::Range {
					start: start.as_ref().and_then(written),
					end: end.as_ref().and_then(written),
					inclusive: *inclusive,
				}),
			},
		}
	}
}
