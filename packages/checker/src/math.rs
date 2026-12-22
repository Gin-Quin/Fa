//! Numeric bounds and extrema. Integers select a value by comparison.
//! Floating-point extrema also have to distinguish both zero signs and propagate NaN.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ComparisonOperator, ExpressionKind, Integer, Overflow, Type};
use crate::codes;
use crate::intervals::{self, Interval};
use crate::scopes::Body;
use crate::values::{Value, Wants};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Extremum {
	Minimum,
	Maximum,
}

impl Extremum {
	fn of(self, left: Interval, right: Interval) -> Interval {
		let select = match self {
			Self::Minimum => Integer::min,
			Self::Maximum => Integer::max,
		};
		Interval {
			minimum: select(left.minimum, right.minimum),
			maximum: select(left.maximum, right.maximum),
		}
	}
}

impl<'tree> Checker<'tree> {
	pub fn math(
		&mut self,
		body: &mut Body<'tree>,
		name: &str,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let selection = match name {
			"min" => Extremum::Minimum,
			"max" => Extremum::Maximum,
			_ => {
				self.error(
					codes::UNKNOWN_MEMBER,
					format!("`Math` has no member `{name}`"),
					span,
				);
				return None;
			}
		};
		let operation = format!("Math.{name}");
		// Both extrema are symmetric. Keep the written evaluation order.
		let arguments =
			self.builtin_arguments(&operation, span, arguments, ["a", "b"].into_iter())?;
		let wants = Wants::NumericOperand(None);
		let left = self.value(body, arguments[0].1, wants)?;
		if !left.effects.completes {
			return Some(left.at(span));
		}
		let right = self.value(body, arguments[1].1, wants)?;
		self.check_operands([&left, &right], Wants::Operand)?;
		if !right.effects.completes {
			return Some(right.after(left).at(span));
		}
		let left = self.present(left, &operation)?;
		let right = self.present(right, &operation)?;
		let left = self.math_operand(left, right.value_type())?;
		let right = self.math_operand(right, left.value_type())?;
		let value_type = match (left.value_type(), right.value_type()) {
			(Type::Integer(_), Type::Integer(_)) => {
				let destination =
					self.destination(Wants::Value, &[&left.expression, &right.expression], span)?;
				let range = selection.of(left.side().interval, right.side().interval);
				// A literal can extend the usual destination beyond a sized operand.
				if Interval::of(destination).contains(range) {
					Type::Integer(destination)
				} else if Interval::of(self.integer()).contains(range) {
					Type::Integer(self.integer())
				} else {
					self.error(
						codes::MIXED_INTEGER_TYPES,
						"Give the two arguments a common integer type",
						span,
					);
					return None;
				}
			}
			(a, b) if a == b && a.is_number() => a,
			(a, b) if a.is_number() && b.is_number() => {
				self.mixed_numbers(&left, &operation, &right);
				return None;
			}
			_ => {
				self.error(
					codes::TYPE_MISMATCH,
					format!("`{operation}` takes two numbers of the same kind"),
					span,
				);
				return None;
			}
		};
		self.extremum(body, selection, left, right, value_type, span)
	}

	/// A literal may need the width of its neighbour before the selection
	/// captures it in a temporary. It cannot be stored in a narrower Integer.
	fn math_operand(&mut self, value: Value, other: Type) -> Option<Value> {
		let mut value = self.adapted(value, other)?;
		if value.integer_literal
			&& let Type::Integer(integer) = other
			&& integer.base.is_wide()
			&& !Interval::of(self.integer()).contains(value.side().interval)
		{
			let wide = integer.base.whole(self.target);
			if !Interval::of(wide).contains(value.side().interval) {
				self.error(
					codes::MIXED_INTEGER_TYPES,
					"Give the two arguments a common integer type",
					value.span(),
				);
				return None;
			}
			value.expression.value_type = Type::Integer(wide);
		}
		Some(value)
	}

	pub fn clamp(
		&mut self,
		body: &mut Body<'tree>,
		receiver: Value,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let value_type = receiver.value_type();
		let types = [("min", value_type), ("max", value_type)];
		self.builtin_operation(
			body,
			receiver,
			arguments,
			("clamp", &types),
			span,
			|checker, body, receiver, mut values| {
				let upper = values.pop()?;
				let lower = values.pop()?;
				checker.clamped(body, receiver, lower, upper, span)
			},
		)
	}

	pub(crate) fn clamped(
		&mut self,
		body: &mut Body<'tree>,
		receiver: Value,
		lower: Value,
		upper: Value,
		span: SourceSpan,
	) -> Option<Value> {
		let value_type = receiver.value_type();
		let at_least = self.extremum(body, Extremum::Maximum, receiver, lower, value_type, span)?;
		self.extremum(body, Extremum::Minimum, at_least, upper, value_type, span)
	}

	fn extremum(
		&mut self,
		body: &mut Body<'tree>,
		selection: Extremum,
		left: Value,
		right: Value,
		value_type: Type,
		span: SourceSpan,
	) -> Option<Value> {
		let maximum = selection == Extremum::Maximum;
		if value_type.is_float() || value_type == Type::Percentage {
			let effects = left.effects.then(right.effects);
			let kind = ExpressionKind::FloatExtremum {
				maximum,
				left: Box::new(left.expression),
				right: Box::new(right.expression),
			};
			return Some(Value::new(kind, value_type, span).with(None, effects));
		}
		let interval = selection.of(left.side().interval, right.side().interval);
		let mut result = self.capture(
			body,
			left,
			span,
			right.effects.has_effect,
			|checker, body, first| {
				let left = checker.local_value(body, first, span)?;
				checker.held(body, right, span, |checker, body, second| {
					let right = checker.local_value(body, second, span)?;
					let operator = if maximum {
						ComparisonOperator::Greater
					} else {
						ComparisonOperator::Less
					};
					let condition =
						checker.compared(vec![left.clone(), right.clone()], &[operator], span)?;
					Some(Value::choice(condition, left, right, value_type, span))
				})
			},
		)?;
		result.interval = Some(interval);
		Some(result)
	}

	pub fn integer_absolute(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		span: SourceSpan,
	) -> Option<Value> {
		let source = value.side().interval;
		if source.minimum >= 0 {
			return Some(value.at(span));
		}
		let (value_type, overflow, interval, zero) = match value.value_type() {
			Type::BigInt => (
				Type::BigInt,
				Overflow::Impossible,
				Interval {
					minimum: Integer::ZERO,
					..Interval::big()
				},
				Value::big_integer(Integer::ZERO, span),
			),
			Type::Integer(integer) => {
				let base = integer.base.whole(self.target);
				let exact = Interval {
					minimum: (-source.maximum).max(Integer::ZERO),
					maximum: source.maximum.max(-source.minimum),
				};
				let (overflow, interval) =
					self.overflow(intervals::verdict(exact, Interval::of(base)), base, span)?;
				(
					Type::Integer(base),
					overflow,
					interval,
					Value::integer(Integer::ZERO, Type::Integer(base), span),
				)
			}
			_ => unreachable!("integer absolute value"),
		};
		let mut result = self.held(body, value, span, |checker, body, local| {
			let value = checker.local_value(body, local, span)?;
			let negative =
				checker.compared(vec![value.clone(), zero], &[ComparisonOperator::Less], span)?;
			let opposite = Value::new(
				ExpressionKind::Negate {
					operand: Box::new(value.expression.clone()),
					overflow,
				},
				value_type,
				span,
			);
			Some(Value::choice(negative, opposite, value, value_type, span))
		})?;
		result.interval = Some(interval);
		Some(result)
	}
}
