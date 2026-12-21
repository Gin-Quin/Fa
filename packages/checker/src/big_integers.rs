//! Big integers keep their exact literal. The fact engine needs only ordinary
//! bounds, comparisons with zero and whether a narrowing conversion can fit.

use fa_parser::SourceSpan;
use num_bigint::{BigInt, Sign};

use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, ComparisonOperator, ExpressionKind, Integer, Overflow, Type,
};
use crate::codes;
use crate::intervals::{self, Interval};
use crate::scopes::Body;
use crate::values::{Effects, Value};

impl Interval {
	/// The outer intervals represent unbounded tails. Never fold two enormous
	/// values to the same constant or propagate a finite bound from a tail.
	pub fn big() -> Interval {
		let end: Integer = Integer::ONE << 130;
		Interval {
			minimum: -end,
			maximum: end,
		}
	}

	fn for_big(value: &BigInt) -> Interval {
		if let Ok(n) = i128::try_from(value) {
			return Interval::exact(n);
		}
		if let Ok(n) = u128::try_from(value) {
			return Interval::exact(n);
		}
		match value.sign() {
			Sign::Minus => Interval {
				maximum: Integer::new(i128::MIN) - 1,
				..Self::big()
			},
			_ => Interval {
				minimum: Integer::from(u128::MAX) + 1,
				..Self::big()
			},
		}
	}

	pub fn big_operation(
		operator: ArithmeticOperator,
		left: Interval,
		right: Interval,
	) -> Interval {
		let known = Interval {
			minimum: Integer::new(i128::MIN),
			maximum: Integer::from(u128::MAX),
		};
		if !known.contains(left) || !known.contains(right) {
			return Self::big();
		}
		let result = intervals::arithmetic(operator, left, right);
		if known.contains(result) {
			result
		} else if result.maximum < known.minimum {
			Interval {
				maximum: known.minimum - 1,
				..Self::big()
			}
		} else if result.minimum > known.maximum {
			Interval {
				minimum: known.maximum + 1,
				..Self::big()
			}
		} else {
			Self::big()
		}
	}
}

impl Value {
	pub fn big_literal(text: &str, span: SourceSpan) -> Option<Value> {
		let unsigned = text.strip_prefix('-').unwrap_or(text).strip_suffix('n')?;
		let (radix, digits) = match unsigned.get(..2) {
			Some("0b") => (2, &unsigned[2..]),
			Some("0o") => (8, &unsigned[2..]),
			Some("0x") => (16, &unsigned[2..]),
			_ => (10, unsigned),
		};
		let magnitude = BigInt::parse_bytes(digits.as_bytes(), radix)?;
		let number = if text.starts_with('-') {
			-magnitude
		} else {
			magnitude
		};
		Some(Value::big(number, span))
	}

	pub fn big_integer(value: Integer, span: SourceSpan) -> Value {
		let magnitude = BigInt::from(value.unsigned_abs().as_u128());
		Self::big(if value < 0 { -magnitude } else { magnitude }, span)
	}

	fn big(number: BigInt, span: SourceSpan) -> Value {
		let interval = Interval::for_big(&number);
		Value::new(ExpressionKind::BigInt(number), Type::BigInt, span)
			.with(Some(interval), Effects::NONE)
	}
}

impl<'tree> Checker<'tree> {
	pub fn big_integer_conversion(&mut self, value: Value, span: SourceSpan) -> Option<Value> {
		let value = self.present(value, "BigInt")?;
		match value.value_type() {
			Type::BigInt => return Some(value.at(span)),
			Type::Integer(_) => {}
			_ => {
				let given = self.describe(value.value_type());
				self.error(
					codes::CONVERSION_TOO_NARROW,
					format!("Cannot convert {given} to `BigInt`: expected an integer"),
					value.span(),
				);
				return None;
			}
		}
		if let ExpressionKind::Integer(integer) = value.expression.kind {
			return Some(Value::big_integer(integer, span));
		}
		let interval = value.side().interval;
		let kind = ExpressionKind::ToBigInt(Box::new(value.expression));
		Some(Value::new(kind, Type::BigInt, span).with(Some(interval), value.effects))
	}

	pub fn big_absolute(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		span: SourceSpan,
	) -> Option<Value> {
		let mut result = self.held(body, value, span, |checker, body, local| {
			let value = checker.local_value(body, local, span)?;
			let negative = checker.compared(
				vec![value.clone(), Value::big_integer(Integer::ZERO, span)],
				&[ComparisonOperator::Less],
				span,
			)?;
			let opposite = Value::new(
				ExpressionKind::Negate {
					operand: Box::new(value.expression.clone()),
					overflow: Overflow::Impossible,
				},
				Type::BigInt,
				span,
			);
			Some(Value::choice(negative, opposite, value, Type::BigInt, span))
		})?;
		result.interval = Some(Interval {
			minimum: Integer::ZERO,
			..Interval::big()
		});
		Some(result)
	}
}
