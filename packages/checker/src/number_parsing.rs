//! Text to number conversions. The engines only recognize text. The range
//! proof, the failure paths and the error data are ordinary checked Fa.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ComparisonOperator, ExpressionKind, IntegerType, TemplatePart, Type};
use crate::scopes::Body;
use crate::values::{Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	pub fn parse_number(
		&mut self,
		body: &mut Body<'tree>,
		target: Type,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let operation = format!("{}.parse", self.type_name(target));
		self.argument_count(&operation, span, arguments, ["text"].into_iter())?;
		let input = self.value(body, arguments[0], Wants::Type(Type::String))?;
		self.held(body, input, span, |checker, body, local| {
			let input = checker.local_value(body, local, span)?;
			let input = checker.present(input, &operation)?;
			let (kind, number) = if target.is_float() {
				(
					ExpressionKind::ParseFloat(Box::new(input.expression.clone())),
					Type::Float,
				)
			} else {
				(
					ExpressionKind::ParseInteger(Box::new(input.expression.clone())),
					Type::BigInt,
				)
			};
			let parsed = Value::new(kind, checker.optional(number), span);
			let message = checker.invalid_number(&input, number, span)?;
			let failure = checker.operation_failure(
				body,
				&operation,
				"ParseError",
				vec![input.clone(), message],
				span,
			)?;
			let kind = ExpressionKind::Fallback {
				left: Box::new(parsed.expression),
				right: Box::new(failure.expression),
			};
			let value = Value::new(kind, number, span).with(None, Effects::effect(false, true));
			match target {
				Type::Integer(bounds) => {
					checker.parsed_integer(body, value, input, bounds, &operation, span)
				}
				Type::BigInt => Some(value),
				_ => Some(value.into_float(target)),
			}
		})
	}

	/// Parse to an arbitrary precision integer before comparing with the exact
	/// endpoints. Only a value in range reaches the representation conversion.
	fn parsed_integer(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		input: Value,
		bounds: IntegerType,
		operation: &str,
		span: SourceSpan,
	) -> Option<Value> {
		let target = Type::Integer(bounds);
		let value = self.held(body, value, span, |checker, body, local| {
			let integer = checker.local_value(body, local, span)?;
			let fits = checker.compared(
				vec![
					Value::big_integer(bounds.minimum, span),
					integer.clone(),
					Value::big_integer(bounds.maximum, span),
				],
				&[
					ComparisonOperator::LessOrEqual,
					ComparisonOperator::LessOrEqual,
				],
				span,
			)?;
			let name = checker.type_name(target);
			let message = Value::new(
				ExpressionKind::Template(vec![
					TemplatePart::Expression(input.expression.clone()),
					TemplatePart::Text(format!(" doesn't fit in {name}")),
				]),
				Type::String,
				span,
			);
			let failure = checker.operation_failure(
				body,
				operation,
				"ParseError",
				vec![input, message],
				span,
			)?;
			Some(Value::choice(fits, integer, failure, Type::BigInt, span))
		})?;
		let kind = ExpressionKind::ToInteger(Box::new(value.expression));
		Some(Value::new(kind, target, span).with(None, value.effects))
	}

	fn invalid_number(&mut self, input: &Value, number: Type, span: SourceSpan) -> Option<Value> {
		let suffix = if number == Type::BigInt {
			"an integer"
		} else {
			"a number"
		};
		let message = Value::new(
			ExpressionKind::Template(vec![
				TemplatePart::Text("\"".to_string()),
				TemplatePart::Expression(input.expression.clone()),
				TemplatePart::Text(format!("\" is not {suffix}")),
			]),
			Type::String,
			span,
		);
		let text = |s: &str| Value::new(ExpressionKind::String(s.to_owned()), Type::String, span);
		let empty = self.compared(
			vec![input.clone(), text("")],
			&[ComparisonOperator::Equal],
			span,
		)?;
		Some(Value::choice(
			empty,
			text("the text is empty"),
			message,
			Type::String,
			span,
		))
	}
}
