//! Parsing text into a number or an enumeration. Each lookup returns an
//! optional value and shares the same checked failure path.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ComparisonOperator, ExpressionKind, IntegerType, TemplatePart, Type};
use crate::scopes::Body;
use crate::values::{Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	pub fn parse_text(
		&mut self,
		body: &mut Body<'tree>,
		target: Type,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let operation = format!("{}.parse", self.type_name(target));
		self.argument_count(&operation, span, arguments, ["text"].into_iter())?;
		let input = self.value(body, arguments[0], Wants::Type(Type::String))?;
		self.parse_input(body, target, input, span)
	}

	pub fn parse_input(
		&mut self,
		body: &mut Body<'tree>,
		target: Type,
		input: Value,
		span: SourceSpan,
	) -> Option<Value> {
		let operation = format!("{}.parse", self.type_name(target));
		self.held(body, input, span, |checker, body, local| {
			let input = checker.local_value(body, local, span)?;
			let input = checker.present(input, &operation)?;
			let (kind, result) = if let Type::Enumeration(id) = target {
				(
					checker.enumeration_position(id, &input, span),
					Type::Integer(checker.integer()),
				)
			} else if target.is_float() {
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
			let parsed = Value::new(kind, checker.optional(result), span);
			let message = checker.parse_message(&input, target, span)?;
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
			let value = Value::new(kind, result, span).with(None, Effects::effect(false, true));
			match target {
				Type::Enumeration(id) => Some(Value::array_read(
					checker.enumeration_members(id, span),
					None,
					value,
					target,
					span,
				)),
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

	fn parse_message(&mut self, input: &Value, target: Type, span: SourceSpan) -> Option<Value> {
		let suffix = match target {
			Type::Enumeration(id) => format!("a member of {}", self.types.enumeration_name(id)),
			Type::Integer(_) | Type::BigInt => "an integer".to_owned(),
			_ => "a number".to_owned(),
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
