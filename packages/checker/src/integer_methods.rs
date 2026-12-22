//! An explicit arithmetic method uses the receiver's type, even in a context
//! that would check the corresponding operator against a different range.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, ExpressionKind, Integer, IntegerBase, Overflow, Target, Type,
};
use crate::codes;
use crate::scopes::Body;
use crate::values::Value;

#[derive(Clone, Copy)]
pub struct IntegerMethod<'name> {
	name: &'name str,
	operator: ArithmeticOperator,
	overflow: Overflow,
}

impl<'name> IntegerMethod<'name> {
	pub fn is_power(self) -> bool {
		self.operator == ArithmeticOperator::Power
	}

	pub fn named(name: &'name str) -> Option<Self> {
		let (suffix, overflow) = [
			("wrapping", Overflow::Wrap),
			("saturating", Overflow::Saturate),
			("checked", Overflow::None),
		]
		.into_iter()
		.find_map(|(prefix, policy)| Some((name.strip_prefix(prefix)?, policy)))?;
		let operator = match suffix {
			"Add" => ArithmeticOperator::Add,
			"Sub" => ArithmeticOperator::Subtract,
			"Mul" => ArithmeticOperator::Multiply,
			"Pow" => ArithmeticOperator::Power,
			_ => return None,
		};
		Some(Self {
			name,
			operator,
			overflow,
		})
	}
}

impl<'tree> Checker<'tree> {
	pub fn integer_method(
		&mut self,
		body: &mut Body<'tree>,
		receiver: Value,
		method: IntegerMethod<'_>,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let power = method.is_power();
		let name = method.name;
		let value_type = receiver.value_type();
		let parameter = if power { "exponent" } else { "other" };
		let parameters = [(parameter, value_type)];
		let argument = self.single_argument(name, span, arguments, parameter)?;
		let (values, _) = self.arguments(
			body,
			&[argument],
			if power { &[] } else { &parameters },
			None,
		);
		self.integer_operation(body, receiver, method, values?.pop()?, span)
	}

	pub(crate) fn integer_operation(
		&mut self,
		body: &mut Body<'tree>,
		receiver: Value,
		method: IntegerMethod<'_>,
		mut other: Value,
		span: SourceSpan,
	) -> Option<Value> {
		let IntegerMethod {
			name,
			operator,
			overflow,
		} = method;
		let value_type = receiver.value_type();
		if !other.effects.completes {
			return Some(other.after(receiver).at(span));
		}
		if method.is_power() {
			if !matches!(other.value_type(), Type::Integer(_)) {
				let given = self.describe(other.value_type());
				self.error(
					codes::TYPE_MISMATCH,
					format!("`{name}` needs an integer exponent, but this is {given}"),
					other.span(),
				);
				return None;
			}
			other = self.checked_operand(body, operator, other)?;
		}
		let mut effects = receiver.effects.then(other.effects);
		let arithmetic = ExpressionKind::Arithmetic {
			operator,
			left: Box::new(receiver.expression),
			right: Box::new(other.expression),
			overflow,
		};
		let result = if overflow == Overflow::None {
			// The method always has its declared error, even with constant inputs.
			// Only the failure path constructs its payload.
			let message = format!(
				"integer overflow: the result of {name} doesn't fit in {}",
				self.type_name(value_type)
			);
			let message = Value::new(ExpressionKind::String(message), Type::String, span);
			let failure =
				self.operation_failure(body, name, "ArithmeticError", vec![message], span)?;
			effects = effects.either(failure.effects);
			let checked = Value::new(arithmetic, self.optional(value_type), span);
			ExpressionKind::Fallback {
				left: Box::new(checked.expression),
				right: Box::new(failure.expression),
			}
		} else if self.target == Target::JavaScript && value_type == Type::Integer(self.integer()) {
			// Wrapping and saturation operate at 64 bits. The final store into
			// Integer requires an unconditional check against the JS safe range.
			let wide = Type::Integer(IntegerBase::Int64.whole(self.target));
			let value = Value::new(arithmetic, wide, span);
			let zero = Value::integer(Integer::ZERO, wide, span);
			ExpressionKind::Arithmetic {
				operator: ArithmeticOperator::Add,
				left: Box::new(value.expression),
				right: Box::new(zero.expression),
				overflow: Overflow::Stop,
			}
		} else {
			arithmetic
		};
		Some(Value::new(result, value_type, span).with(None, effects))
	}
}
