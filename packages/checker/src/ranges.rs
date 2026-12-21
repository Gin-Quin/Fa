//! A stored `Range` is an ordinary record. Its start presence is the one
//! fact needed to refuse an iteration known to have no first value.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ExpressionKind, Field, LocalId, ObjectPart, PathStep, Type};
use crate::codes;
use crate::facts::Side;
use crate::intervals::Interval;
use crate::scopes::Body;
use crate::syntax::{self, later};
use crate::values::{Effects, Value, Wants};

pub struct RangeBounds {
	pub start: Option<Value>,
	pub end: Option<Value>,
}

impl<'tree> Checker<'tree> {
	pub fn range_type(&mut self) -> Type {
		let endpoint = self.optional(Type::Integer(self.integer()));
		Type::Object(self.types.add_object(vec![
			Field::new("start".into(), endpoint),
			Field::new("end".into(), endpoint),
			Field::new("includesEnd".into(), Type::Boolean),
		]))
	}

	pub fn is_range(&self, value_type: Type) -> bool {
		let Type::Object(id) = value_type else {
			return false;
		};
		let [start, end, inclusive] = self.types.fields(id) else {
			return false;
		};
		start.name == "start"
			&& end.name == "end"
			&& inclusive.name == "includesEnd"
			&& inclusive.value_type == Type::Boolean
			&& start.value_type == end.value_type
			&& matches!(start.value_type, Type::Union(union)
				if self.types.alternatives(union) == [Type::None, Type::Integer(self.integer())])
	}

	/// Read the two endpoints in order and keep the facts of each for slices.
	pub fn range_bounds(
		&mut self,
		body: &mut Body<'tree>,
		range: &syntax::Range,
	) -> Option<RangeBounds> {
		let mut read = |index| {
			let value = self.operand(body, index, Wants::Operand)?;
			if !matches!(value.value_type(), Type::Integer(_)) {
				self.error(
					codes::RANGE_BOUND,
					"A range bound must be an integer",
					value.span(),
				);
				return None;
			}
			self.typed(
				body,
				value,
				Wants::Type(Type::Integer(self.integer())),
				false,
			)
		};
		let start = match range.start {
			Some(index) => Some(read(index)?),
			None => None,
		};
		let end = match range.end {
			Some(index) => Some(read(index)?),
			None => None,
		};
		Some(RangeBounds { start, end })
	}

	pub fn range_value(&mut self, body: &mut Body<'tree>, range: syntax::Range) -> Option<Value> {
		let bounds = self.range_bounds(body, &range)?;
		let mut effects = Effects::NONE;
		let mut parts = Vec::new();
		for (position, bound) in [bounds.start, bounds.end].into_iter().enumerate() {
			let value =
				bound.unwrap_or_else(|| Value::new(ExpressionKind::None, Type::None, range.span));
			effects = effects.then(value.effects);
			parts.push(ObjectPart::Value(position, value.expression));
		}
		parts.push(ObjectPart::Value(
			2,
			Value::boolean(range.inclusive, range.span).expression,
		));
		Some(
			Value::new(ExpressionKind::Object(parts), self.range_type(), range.span)
				.with(None, effects),
		)
	}

	pub fn membership(
		&mut self,
		body: &mut Body<'tree>,
		value: usize,
		collection: usize,
		negated: bool,
		span: SourceSpan,
	) -> Option<Value> {
		if syntax::range(self.tree, collection).is_some() {
			self.warning(
				codes::LITERAL_MEMBERSHIP,
				"A literal range is a pattern: remove `in`",
				span,
			);
			return self.is_expression(body, value, collection, negated, span);
		}
		let (item, range) = self.key_set_operands(body, value, collection, Wants::Value)?;
		if self
			.expected_flags(Wants::Type(range.value_type()))
			.is_some()
		{
			return self.flag_membership(item, range, negated, span);
		}
		if !self.is_range(range.value_type()) {
			if matches!(range.value_type(), Type::Array(_)) {
				self.later(later("membership in a collection", 2), span);
			} else {
				self.error(
					codes::NOT_A_COLLECTION,
					format!(
						"Cannot test membership in {}",
						self.describe(range.value_type())
					),
					range.span(),
				);
			}
			return None;
		}
		let integer = Type::Integer(self.integer());
		let item = self.typed(body, item, Wants::Type(integer), false)?;
		let effects = item.effects.then(range.effects);
		let kind = ExpressionKind::InRange {
			item: Box::new(item.expression),
			range: Box::new(range.expression),
		};
		let test = Value::new(kind, Type::Boolean, span).with(None, effects);
		Some(if negated { Self::negation(test) } else { test })
	}

	pub fn fact_range(&self, value_type: Type) -> Option<Interval> {
		if self.is_range(value_type) {
			Interval::of_type(Type::Boolean)
		} else {
			Interval::of_type(value_type)
		}
	}

	pub fn start_presence(&self, value: &Value) -> Side {
		if self.is_range(value.value_type()) {
			if let ExpressionKind::Object(parts) = &value.expression.kind {
				for part in parts {
					if let ObjectPart::Value(0, start) = part {
						return presence(start.value_type);
					}
				}
			}
			if value.interval.is_some() {
				return value.side();
			}
		}
		Side::within(Interval {
			minimum: 0.into(),
			maximum: 1.into(),
		})
	}

	pub fn write_start(&self, body: &mut Body, local: LocalId, path: &[PathStep], given: Type) {
		if let [PathStep::Field(record, 0)] = path
			&& self.is_range(*record)
			&& body
				.local(local)
				.is_some_and(|state| state.value_type == Some(*record))
		{
			body.facts.assign(local, presence(given));
		}
	}
}

fn presence(value_type: Type) -> Side {
	Side::within(match value_type {
		Type::None => Interval::exact(0),
		Type::Integer(_) => Interval::exact(1),
		_ => Interval {
			minimum: 0.into(),
			maximum: 1.into(),
		},
	})
}
