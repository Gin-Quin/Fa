//! Built-in function references use the same checked operations as direct
//! calls. A method on a type receives the instance as its first argument.

use fa_parser::SourceSpan;

use super::{BuiltinMember, member_of};
use crate::check::{Checker, checked_body};
use crate::checked::{
	ComparisonOperator, ExpressionKind, FloatFunction, FunctionType, StringOperation, StringSearch,
	TemplatePart, Type,
};
use crate::contracts::Contract;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::values::Value;

pub(super) enum Method {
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

impl Method {
	pub(super) fn named(ty: Type, name: &str) -> Option<Self> {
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
		method: Method,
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
		let output = match method {
			Method::Parse => self.propagating(&mut body, span, |checker, body| {
				checker.parse_input(body, target, input, span)
			})?,
			Method::Round(operation) => {
				let Type::Integer(bounds) = target else {
					return None;
				};
				let label = format!("{}.{}", self.type_name(target), name);
				self.propagating(&mut body, span, |checker, body| {
					checker.rounded_integer(body, bounds, operation, input, &label, span)
				})?
			}
			Method::Float(operation) => input.float_method(operation, span),
			Method::Absolute => self.integer_absolute(&mut body, input, span)?,
			Method::Transform(operation) => {
				self.string_transformation(input, operation, inputs, span)
			}
			Method::Search(operation) => {
				self.search_string(input, inputs.pop()?, operation, span)?
			}
			Method::Item if name == "get" => {
				self.string_item(&mut body, input, inputs.pop()?, None, span)?
			}
			Method::Item => self.propagating(&mut body, span, |checker, body| {
				checker.string_item(body, input, inputs.pop()?, Some(name), span)
			})?,
			Method::Clamp => {
				let upper = inputs.pop()?;
				self.clamped(&mut body, input, inputs.pop()?, upper, span)?
			}
			Method::Encode => self.encode_utf8(input, span),
			Method::IsEmpty => {
				let length = self.length(input, span);
				let zero = Value::integer(0.into(), Type::Integer(self.integer()), span);
				self.compared(vec![length, zero], &[ComparisonOperator::Equal], span)?
			}
			Method::ToString => Value::new(
				ExpressionKind::Template(vec![TemplatePart::Expression(input.expression)]),
				Type::String,
				span,
			),
		};
		let result = output.value_type();
		let errors = body.errors;
		let checked = checked_body(body, output.into_block().block)?;
		let id = self.generated_function("method", span, parameters.len(), result, checked);
		let ty = self.types.function_type(FunctionType {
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
