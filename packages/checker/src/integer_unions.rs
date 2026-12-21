//! Disjoint integer alternatives of each storage kind share an IR integer. The checker retains
//! each range for coverage and tests, alongside the payload's numeric facts.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	Expression, ExpressionKind, IntegerBase, IntegerType, LocalId, Target, Type, Types,
};
use crate::codes;
use crate::facts::{Condition, Side};
use crate::integer_set::IntegerSet;
use crate::intervals::Interval;
use crate::scopes::Body;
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
	pub fn integer_side(&mut self, local: LocalId, position: Side, bounds: Interval) -> Side {
		let Some(origin) = position.origin else {
			return Side::within(bounds);
		};
		let payload = &mut self.locals[local.0 as usize].integer_payload;
		if let Some((source, side)) = payload.as_deref()
			&& origin == *source
		{
			let resolved = self.facts.resolve(*side);
			if resolved.origin.is_some() {
				return resolved;
			}
		}
		let side = self.facts.new_value(bounds);
		*payload = Some(Box::new((origin, side)));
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
		let default_wide = !Interval::bounds(Target::JavaScript).contains(self.side().interval);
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
	pub fn fits_union(
		&mut self,
		span: SourceSpan,
		literal: bool,
		range: Interval,
		expected: Type,
	) -> bool {
		if self
			.types
			.integer_destination(expected, range, false)
			.is_some()
		{
			return true;
		}
		let (code, subject) = if literal && range.minimum == range.maximum {
			(
				codes::LITERAL_DOES_NOT_FIT,
				format!("{} doesn't fit", range.minimum),
			)
		} else {
			(
				codes::MAY_NOT_FIT,
				format!("{} may not fit", self.subject(span)),
			)
		};
		self.error(
			code,
			format!("{subject} in `{}`", self.type_name(expected)),
			span,
		);
		false
	}
}
