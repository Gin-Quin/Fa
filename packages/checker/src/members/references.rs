//! Built-in function references use the same checked operations as direct
//! calls. A method on a type receives the instance as its first argument.

use fa_parser::SourceSpan;

use super::{BuiltinMember, member_of};
use crate::check::{Checker, checked_body};
use crate::checked::{
	BitOperator, ComparisonOperator, ExpressionKind, FloatFunction, FunctionType, StringOperation,
	StringSearch, TemplatePart, Type,
};
use crate::contracts::Contract;
use crate::integer_methods::IntegerMethod;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::values::Value;

pub(super) enum Method<'name> {
	Arithmetic(IntegerMethod<'name>),
	Bits(BitOperator),
	Parse,
	Round(FloatFunction),
	Float(FloatFunction),
	Absolute,
	Transform(StringOperation),
	Search(StringSearch),
	Item,
	Clamp,
	IsEmpty,
	Encode,
	ToString,
}

impl<'name> Method<'name> {
	pub(super) fn named(ty: Type, name: &'name str) -> Option<Self> {
		if let Some(member) = member_of(ty, true, name) {
			return match member {
				BuiltinMember::Parse => Some(Self::Parse),
				BuiltinMember::Rounded(function) => Some(Self::Round(function)),
				_ => None,
			};
		}
		if let Some(BuiltinMember::Method(function)) = member_of(ty, false, name) {
			return Some(Self::Float(function));
		}
		match (ty, name) {
			(_, "toString") => Some(Self::ToString),
			(Type::Integer(_) | Type::BigInt, "abs") => Some(Self::Absolute),
			(Type::String, "isEmpty") => Some(Self::IsEmpty),
			(Type::String, "toUtf8") => Some(Self::Encode),
			(Type::String, "get" | "codeUnitAt") => Some(Self::Item),
			(Type::String, _) => StringOperation::named(ty, name)
				.map(Self::Transform)
				.or_else(|| StringSearch::named(name).map(Self::Search)),
			(ty, "clamp") if ty.is_float() || matches!(ty, Type::Integer(_)) => Some(Self::Clamp),
			(Type::Integer(_), _) => IntegerMethod::named(name)
				.map(Self::Arithmetic)
				.or_else(|| BitOperator::named(name).map(Self::Bits)),
			_ => None,
		}
	}
}

impl Checker<'_> {
	pub(crate) fn parse_reference(&mut self, target: Type, span: SourceSpan) -> Option<Value> {
		self.method_reference(target, Method::Parse, "parse", span)
	}

	pub(super) fn method_reference(
		&mut self,
		target: Type,
		method: Method<'_>,
		name: &str,
		span: SourceSpan,
	) -> Option<Value> {
		let parameter = match method {
			Method::Parse => Type::String,
			Method::Round(_) => Type::Float,
			_ => target,
		};
		let mut parameters = vec![parameter];
		match method {
			Method::Transform(operation) => {
				parameters.extend(
					self.string_parameters(operation, false)
						.into_iter()
						.map(|(_, ty)| ty),
				);
			}
			Method::Arithmetic(method) if method.is_power() => {
				parameters.push(Type::Integer(self.integer()))
			}
			Method::Bits(BitOperator::Not) => {}
			Method::Bits(BitOperator::ShiftLeft | BitOperator::ShiftRight) => {
				parameters.push(Type::Integer(self.integer()))
			}
			Method::Arithmetic(_) | Method::Bits(_) => parameters.push(target),
			Method::Search(_) => parameters.push(Type::String),
			Method::Item => parameters.push(Type::Integer(self.integer())),
			Method::Clamp => parameters.extend([target, target]),
			_ => {}
		}
		let mut body = Body::new(ReturnRule::NotWritten);
		let mut inputs = Vec::new();
		for &parameter in &parameters {
			let slot = body
				.declare("", span, LocalKind::Parameter, Some(parameter))
				.ok()?;
			inputs.push(self.local_value(&mut body, slot, span)?);
		}
		let input = inputs.remove(0);
		let output = self.wrapper_operation(&mut body, |checker, body| {
			Some(match method {
				Method::Parse => checker.parse_input(body, target, input, span)?,
				Method::Arithmetic(method) => {
					checker.integer_operation(body, input, method, inputs.pop()?, span)?
				}
				Method::Bits(operator) => {
					checker.bit_operation(body, input, operator, name, inputs.pop(), span)?
				}
				Method::Round(operation) => {
					let Type::Integer(bounds) = target else {
						return None;
					};
					let label = format!("{}.{}", checker.type_name(target), name);
					checker.rounded_integer(body, bounds, operation, input, &label, span)?
				}
				Method::Float(operation) => input.float_method(operation, span),
				Method::Absolute => checker.integer_absolute(body, input, span)?,
				Method::Transform(operation) => {
					checker.string_transformation(input, operation, inputs, span)
				}
				Method::Search(operation) => {
					checker.search_string(input, inputs.pop()?, operation, span)?
				}
				Method::Item => checker.string_item(
					body,
					input,
					inputs.pop()?,
					(name != "get").then_some(name),
					span,
				)?,
				Method::Clamp => {
					let upper = inputs.pop()?;
					checker.clamped(body, input, inputs.pop()?, upper, span)?
				}
				Method::Encode => checker.encode_utf8(input, span),
				Method::IsEmpty => {
					let length = checker.length(input, span);
					let zero = Value::integer(0.into(), Type::Integer(checker.integer()), span);
					checker.compared(vec![length, zero], &[ComparisonOperator::Equal], span)?
				}
				Method::ToString => Value::new(
					ExpressionKind::Template(vec![TemplatePart::Expression(input.expression)]),
					Type::String,
					span,
				),
			})
		})?;
		let result = output.value_type();
		let errors = body.errors;
		let checked = checked_body(body, output.into_block().block)?;
		let id = self.generated_function("method", span, parameters.len(), result, checked);
		let ty = self.add_signature(FunctionType {
			is_lent: false,
			is_async: false,
			prints_arguments: false,
			parameters,
			names: Vec::new(),
			variadic: false,
			result,
			errors,
			contract: Contract::default(),
		});
		Some(Value::new(
			ExpressionKind::Closure(id, Vec::new()),
			ty,
			span,
		))
	}
}
