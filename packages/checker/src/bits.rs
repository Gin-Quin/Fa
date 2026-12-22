//! Integer methods work on the entire word, even if a range refines the receiver.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	BitOperator, ComparisonOperator, ExpressionKind, IntegerBase, TemplatePart, Type,
};
use crate::codes;
use crate::facts::{Condition, Proof, Side};
use crate::intervals::Interval;
use crate::scopes::Body;
use crate::values::Value;

impl BitOperator {
	pub fn named(name: &str) -> Option<Self> {
		Some(match name {
			"bitAnd" => Self::And,
			"bitOr" => Self::Or,
			"bitXor" => Self::Xor,
			"bitNot" => Self::Not,
			"shiftLeft" => Self::ShiftLeft,
			"shiftRight" => Self::ShiftRight,
			_ => return None,
		})
	}
}

impl IntegerBase {
	fn bit_width(self) -> i128 {
		match self {
			Self::Int8 | Self::UInt8 => 8,
			Self::Int16 | Self::UInt16 => 16,
			Self::Int32 | Self::UInt32 => 32,
			Self::Integer | Self::Int64 | Self::UInt64 => 64,
			Self::Int128 | Self::UInt128 => 128,
		}
	}
}

impl<'tree> Checker<'tree> {
	pub fn bits(
		&mut self,
		body: &mut Body<'tree>,
		receiver: Value,
		operator: BitOperator,
		name: &str,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let Type::Integer(integer) = receiver.value_type() else {
			return None;
		};
		let base = integer.base;
		let result = Type::Integer(base.whole(self.target));
		let parameter = match operator {
			BitOperator::Not => None,
			BitOperator::ShiftLeft | BitOperator::ShiftRight => {
				Some(("amount", Type::Integer(self.integer())))
			}
			_ => Some(("other", result)),
		};
		let argument = if let Some((parameter, _)) = parameter {
			Some(self.single_argument(name, span, arguments, parameter)?)
		} else {
			self.argument_count(name, span, arguments, std::iter::empty())?;
			None
		};
		let (values, _) = self.arguments(body, argument.as_slice(), parameter.as_slice(), None);
		self.bit_operation(body, receiver, operator, name, values?.pop(), span)
	}

	pub(crate) fn bit_operation(
		&mut self,
		body: &mut Body<'tree>,
		receiver: Value,
		operator: BitOperator,
		name: &str,
		argument: Option<Value>,
		span: SourceSpan,
	) -> Option<Value> {
		let Type::Integer(integer) = receiver.value_type() else {
			return None;
		};
		let base = integer.base;
		let result = Type::Integer(base.whole(self.target));
		let mut effects = receiver.effects;
		let argument = if let Some(mut value) = argument {
			if !value.effects.completes {
				return Some(value.after(receiver));
			}
			if matches!(operator, BitOperator::ShiftLeft | BitOperator::ShiftRight) {
				value = self.shift_amount(body, value, base, name)?;
			}
			effects = effects.then(value.effects);
			Some(Box::new(value.expression))
		} else {
			None
		};
		let kind = ExpressionKind::Bits {
			operator,
			receiver: Box::new(receiver.expression),
			argument,
		};
		Some(Value::new(kind, result, span).with(None, effects))
	}

	fn shift_amount(
		&mut self,
		body: &mut Body<'tree>,
		amount: Value,
		base: IntegerBase,
		name: &str,
	) -> Option<Value> {
		let width = base.bit_width();
		let span = amount.span();
		let zero = Side::within(Interval::exact(0));
		let valid = Condition::And(
			Box::new(Condition::at_most(zero, amount.side(), 0)),
			Box::new(Condition::at_most(amount.side(), zero, width - 1)),
		);
		match body.facts.prove_condition(&valid) {
			Proof::Always => return Some(amount),
			Proof::Never => {
				let message = format!("The shift amount is outside 0..{width} for {}", base.name());
				self.error(codes::INVALID_SHIFT, message, span);
				return None;
			}
			Proof::Unknown => {}
		}
		self.held(body, amount, span, |checker, body, local| {
			let value = checker.local_value(body, local, span)?;
			let ty = value.value_type();
			let bound =
				|n: i128| Value::integer_literal(n.into(), Type::Integer(checker.integer()), span);
			let valid = checker.compared(
				vec![bound(0), value.clone(), bound(width)],
				&[ComparisonOperator::LessOrEqual, ComparisonOperator::Less],
				span,
			)?;
			let message = Value::new(
				ExpressionKind::Template(vec![
					TemplatePart::Text("shift amount ".to_owned()),
					TemplatePart::Expression(value.expression.clone()),
					TemplatePart::Text(format!(" is outside 0..{width}")),
				]),
				Type::String,
				span,
			);
			let failure =
				checker.operation_failure(body, name, "ArithmeticError", vec![message], span)?;
			Some(Value::choice(valid, value, failure, ty, span))
		})
	}
}
