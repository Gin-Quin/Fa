//! Disjoint integer alternatives of each storage kind share an IR integer. The checker retains
//! each range for coverage and tests, alongside the payload's numeric facts.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	Expression, ExpressionKind, Integer, IntegerBase, IntegerType, Target, Type, Types,
};
use crate::codes;
use crate::facts::{Condition, Facts, Side};
use crate::integer_set::IntegerSet;
use crate::intervals::Interval;
use crate::scopes::{Body, OffsetRule};
use crate::values::Value;

impl Types {
	pub(crate) fn integers(&self, value_type: Type) -> impl Iterator<Item = IntegerType> + '_ {
		let items = match value_type {
			Type::Union(id) => self.alternatives(id),
			_ => &[],
		};
		let single = match value_type {
			Type::Integer(integer) => Some(integer),
			_ => None,
		};
		single
			.into_iter()
			.chain(items.iter().filter_map(|item| match item {
				Type::Integer(integer) => Some(*integer),
				_ => None,
			}))
	}

	pub(crate) fn only_integers(&self, value_type: Type) -> bool {
		self.members(&value_type)
			.iter()
			.all(|member| matches!(member, Type::Integer(_)))
	}

	pub(crate) fn multiple_integers(&self, value_type: Type) -> bool {
		self.integers(value_type).nth(1).is_some()
	}

	/// The one condition of the separate ranges of a union, like `Integer where self != 0`.
	/// Literals and ranges of several base types keep their own names.
	pub(crate) fn integers_name(&self, value_type: Type, target: Target) -> Option<String> {
		let integers: Vec<_> = self.integers(value_type).collect();
		let first = integers.first()?;
		if integers.len() == 1
			|| integers
				.iter()
				.all(|integer| integer.minimum == integer.maximum)
			|| integers.iter().any(|integer| integer.base != first.base)
		{
			return None;
		}
		let whole = Interval::of(first.base.whole(target));
		let ranges = IntegerSet::from_intervals(integers.iter().copied().map(Interval::of));
		let members: Vec<_> = ranges.clone().into_intervals().collect();
		let gaps: Vec<_> = ranges.complement(whole).into_intervals().collect();
		let (not, parts) = match gaps.len() < members.len() {
			true => (" not", gaps),
			false => ("", members),
		};
		let name = first.base.name();
		if let [Interval { minimum, maximum }] = parts[..]
			&& minimum == maximum
		{
			return Some(format!("{name} where self != {minimum}"));
		}
		let is_exact = parts.iter().all(|part| part.minimum == part.maximum);
		let parts: Vec<_> = parts
			.into_iter()
			.map(|Interval { minimum, maximum }| {
				if minimum == maximum {
					minimum.to_string()
				} else if minimum == whole.minimum {
					format!("..={maximum}")
				} else if maximum == whole.maximum {
					format!("{minimum}..")
				} else {
					format!("{minimum}..={maximum}")
				}
			})
			.collect();
		let is = if is_exact { "" } else { " in" };
		Some(format!(
			"{name} where self is{not}{is} {}",
			parts.join(" | ")
		))
	}

	/// A numeric operation can read either representation. A type test may
	/// need to select one storage kind before comparing the payload.
	pub fn integer_hull(&self, value_type: Type) -> Option<IntegerType> {
		self.integer_storage(value_type, None)
	}

	pub fn both_integer_kinds(&self, value_type: Type) -> bool {
		self.integers(value_type).any(|n| n.base.is_wide())
			&& self.integers(value_type).any(|n| !n.base.is_wide())
	}

	/// A scalar store picks one storage kind. Prefer the operand's own
	/// representation when both alternatives contain the entire interval.
	pub(crate) fn integer_destination(
		&self,
		expected: Type,
		range: Interval,
		prefer_wide: bool,
	) -> Option<bool> {
		[prefer_wide, !prefer_wide].into_iter().find(|&wide| {
			let mut missing = IntegerSet::new(range);
			for item in self.integers(expected).filter(|n| n.base.is_wide() == wide) {
				missing.remove(Interval::of(item));
			}
			missing.is_empty()
		})
	}

	pub fn integer_storage(&self, value_type: Type, wide: Option<bool>) -> Option<IntegerType> {
		self.integers(value_type)
			.filter(|n| wide.is_none_or(|wide| n.base.is_wide() == wide))
			.reduce(|a, b| {
				let minimum = a.minimum.min(b.minimum);
				let maximum = a.maximum.max(b.maximum);
				let base = if a.base == b.base {
					a.base
				} else if a.base.is_wide() || b.base.is_wide() {
					if maximum > i128::MAX {
						IntegerBase::UInt128
					} else {
						IntegerBase::Int128
					}
				} else {
					IntegerBase::Integer
				};
				IntegerType {
					base,
					minimum,
					maximum,
				}
			})
	}
}

impl Body<'_> {
	/// The union position can be known while its payload is still unknown.
	/// A write or a join may give the position a new identity.
	pub fn integer_side(&mut self, position: Side, bounds: Interval) -> Side {
		let Some(origin) = position.origin else {
			return Side::within(bounds);
		};
		if let Some(side) = self.integer_payloads.get(&(origin, bounds)) {
			let resolved = self.facts.resolve(*side);
			if resolved.origin.is_some() {
				return resolved;
			}
		}
		let side = self.facts.new_value(bounds);
		self.integer_payloads.insert((origin, bounds), side);
		side
	}
}

impl Value {
	pub fn numeric_side(&self, types: &Types) -> Side {
		let Some(range) = types.integer_hull(self.value_type()).map(Interval::of) else {
			return self.side();
		};
		let Some(side) = self.integer_payload.as_deref() else {
			return if matches!(self.value_type(), Type::Integer(_)) {
				self.side()
			} else {
				Side::within(range)
			};
		};
		if range.contains(side.interval) {
			return *side;
		}
		Side::within(if range.is_disjoint(side.interval) {
			range
		} else {
			Interval {
				minimum: range.minimum.max(side.interval.minimum),
				maximum: range.maximum.min(side.interval.maximum),
			}
		})
	}

	/// The integer read after a kind test, or a union consisting only of integers.
	pub fn into_integer_value(mut self, types: &Types) -> Self {
		let Some(integer) = types.integer_hull(self.value_type()) else {
			return self;
		};
		let side = self.numeric_side(types);
		if types.both_integer_kinds(self.value_type())
			&& !matches!(self.expression.kind, ExpressionKind::Local(_))
		{
			// A field, item or block can still produce either representation.
			// Local reads already project to their checked type in lowering.
			self.expression = Expression {
				span: self.span(),
				value_type: Type::Integer(integer),
				kind: ExpressionKind::ToInteger(Box::new(self.expression)),
			};
		} else {
			self.expression.value_type = Type::Integer(integer);
		}
		self.narrowed_from = None;
		self.integer_payload = None;
		self.interval = Some(side.interval);
		self.origin = side.origin;
		self
	}

	/// A bare IR constant no longer carries its Fa type. Materialize a
	/// typed store when the representation matters at a union boundary.
	pub fn into_integer_alternative(mut self, types: &Types, expected: Type) -> Option<Self> {
		let Type::Integer(source) = self.value_type() else {
			return Some(self);
		};
		let wide =
			types.integer_destination(expected, self.side().interval, source.base.is_wide())?;
		let constant = matches!(self.expression.kind, ExpressionKind::Integer(_));
		let default_wide = !Interval::bounds(Target::Bun).contains(self.side().interval);
		if wide != source.base.is_wide() || constant && wide != default_wide {
			self.expression = Expression {
				span: self.span(),
				value_type: Type::Integer(types.integer_storage(expected, Some(wide))?),
				kind: ExpressionKind::ToInteger(Box::new(self.expression)),
			};
			self.integer_literal = false;
		}
		Some(self)
	}

	pub fn integer_kind(&self, checker: &Checker, wide: Option<bool>) -> Condition {
		let Type::Union(union) = self.value_type() else {
			return Condition::holds(Side::within(Interval::exact(1)));
		};
		Condition::any(
			&checker
				.types
				.integers(self.value_type())
				.filter(|n| wide.is_none_or(|wide| n.base.is_wide() == wide))
				.map(|n| self.holds(checker, union, Type::Integer(n)))
				.collect::<Vec<_>>(),
		)
	}

	/// A range may cover every value of one alternative, some of another,
	/// and none of a third. Tighten both branches by testing positions too.
	pub fn in_integer_range(
		&self,
		checker: &Checker,
		range: Interval,
		bounds: Condition,
		wide: Option<bool>,
	) -> Condition {
		let Type::Union(union) = self.value_type() else {
			return bounds;
		};
		let mut possible = Vec::new();
		let mut covered = Vec::new();
		for integer in checker.types.integers(self.value_type()) {
			let whole = Interval::of(integer);
			if wide.is_some_and(|wide| integer.base.is_wide() != wide) || range.is_disjoint(whole) {
				continue;
			}
			let member = self.holds(checker, union, Type::Integer(integer));
			if range.contains(whole) {
				covered.push(member.clone());
			}
			possible.push(member);
		}
		let positions = Condition::any(&possible);
		if possible.len() == covered.len() {
			return positions;
		}
		Condition::And(Box::new(positions), Box::new(bounds)).covers(&covered)
	}
}

impl Checker<'_> {
	/// Whether each value that an integer can have is in one of the ranges expected. The type of
	/// the integer and an earlier test can exclude the integers between two ranges.
	pub(crate) fn is_in_ranges(&self, facts: &Facts, value: &Value, expected: Type) -> bool {
		let side = value.numeric_side(&self.types);
		let given = value.value_type();
		let ranges = |ty| IntegerSet::from_intervals(self.types.integers(ty).map(Interval::of));
		let mut outside = ranges(expected).complement(side.interval);
		if matches!(given, Type::Union(_)) {
			outside = outside.intersection(&ranges(given));
		}
		let is_mixed = [given, expected]
			.into_iter()
			.any(|ty| self.types.both_integer_kinds(ty));
		match is_mixed {
			true => self
				.types
				.integer_destination(expected, side.interval, false)
				.is_some(),
			false => outside
				.into_intervals()
				.all(|range| !facts.may_be_in(side, range)),
		}
	}

	/// Whether an interval goes where `expected` is.
	pub fn fits(
		&mut self,
		span: SourceSpan,
		is_literal: bool,
		interval: Interval,
		expected: Type,
		rule: OffsetRule,
	) -> bool {
		let destination = self.types.integer_destination(expected, interval, false);
		if destination.is_none() {
			self.misfit(span, is_literal, interval, expected, rule);
		}
		destination.is_some()
	}

	/// Reports an integer that may be outside the type expected. A literal of one value is named
	/// by that value. `rule` chooses the advice: a clause holds no test.
	pub fn misfit(
		&mut self,
		span: SourceSpan,
		is_literal: bool,
		interval: Interval,
		expected: Type,
		rule: OffsetRule,
	) {
		let name = self.describe(expected);
		let minimum = interval.minimum;
		if is_literal && minimum == interval.maximum {
			let message = format!("{minimum} doesn't fit in {name}");
			self.error(codes::LITERAL_DOES_NOT_FIT, message, span);
			return;
		}
		let lowest = self.types.integer_hull(expected).map(|hull| hull.minimum);
		let negative = match minimum < 0 && lowest == Some(Integer::ZERO) {
			true => "may be negative, so it ",
			false => "",
		};
		let advice = match rule {
			OffsetRule::Exact => "state its range in an earlier `where`",
			OffsetRule::Checked | OffsetRule::MustFit => "narrow it with a test first",
		};
		let message = format!(
			"{} {negative}may not fit in {name}: {advice}",
			self.subject(span)
		);
		self.error(codes::MAY_NOT_FIT, message, span);
	}
}
