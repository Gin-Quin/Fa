//! A constraint may require ordinary fields, instance methods, or exactly
//! one alternative of a union. It does not create a runtime wrapper.

use fa_parser::{Name, SourceSpan};

use super::Argument;
use crate::check::Checker;
use crate::checked::{Field, Type};
use crate::codes;
use crate::intervals::Interval;
use crate::syntax::{self, View};

impl Checker<'_> {
	pub fn method_requirement(&self, index: usize) -> bool {
		syntax::is_arrow(self.tree, index)
			&& syntax::signature(self.tree, index).is_ok_and(|signature| {
				signature.parameters.first().is_some_and(|&first| {
					syntax::identifier(self.tree, first)
						.is_some_and(|name| self.text(name) == "self")
				})
			})
	}

	pub(super) fn check_bound(
		&mut self,
		name: Name,
		argument: &mut Argument,
		bound: usize,
		span: SourceSpan,
	) -> Option<()> {
		let one = [bound];
		let bounds = match syntax::view(self.tree, bound) {
			View::Union(types) => types,
			_ => &one,
		};
		let mut selected = None;
		let mut required = None;
		for &index in bounds {
			let expected = self.type_or_constraint(index, false)?;
			let valid = match *argument {
				Argument::Type(ty) => self.satisfies(ty, expected, span, &mut required)?,
				Argument::Integer(number) => {
					matches!(expected,Type::Integer(range) if Interval::of(range).contains(Interval::exact(number)))
				}
				Argument::String(_) => expected == Type::String,
				Argument::Boolean(_) => expected == Type::Boolean,
			};
			if valid && selected.replace(expected).is_some() {
				self.error(
					codes::GENERIC_AMBIGUOUS,
					format!(
						"More than one alternative matches `{}`. Supply an unambiguous type",
						self.text(name)
					),
					span,
				);
				return None;
			}
		}
		if let Some(selected) = selected {
			// A union binds one whole member. Numeric ranges in an argument
			// must not restrict arithmetic inside the generic body.
			if bounds.len() > 1 && selected.is_number() && matches!(argument, Argument::Type(_)) {
				*argument = Argument::Type(selected);
			}
			return Some(());
		}
		if let Some(required) = required {
			self.error(
				codes::GENERIC_METHOD,
				format!(
					"The argument for `{}` needs a matching `{required}` method",
					self.text(name)
				),
				span,
			);
		} else {
			self.error(
				codes::GENERIC_BOUND,
				format!(
					"The argument for `{}` does not satisfy its constraint",
					self.text(name)
				),
				span,
			);
		}
		None
	}

	fn satisfies(
		&mut self,
		ty: Type,
		expected: Type,
		span: SourceSpan,
		missing: &mut Option<String>,
	) -> Option<bool> {
		let Type::Object(id) = expected else {
			return Some(self.types.accepts(expected, ty));
		};
		let fields = self.types.fields(id);
		if !fields.iter().any(|field| field.required_method) {
			return Some(self.types.accepts(expected, ty));
		}
		for index in 0..fields.len() {
			let field = self.types.fields(id)[index].clone();
			if !field.required_method {
				if let Type::Object(object) = ty
					&& let Some((_, actual)) = Field::find(self.types.fields(object), &field.name)
					&& self.types.accepts(field.value_type, actual.value_type)
				{
					continue;
				}
				return Some(false);
			}
			if let Type::Object(object) = ty
				&& let Some((_, actual)) = Field::find(self.types.fields(object), &field.name)
				&& actual.required_method
				&& self.types.accepts(field.value_type, actual.value_type)
			{
				continue;
			}
			if !self.matches_method(ty, &field, span)? {
				*missing = Some(field.name);
				return Some(false);
			}
		}
		Some(true)
	}

	fn matches_method(&mut self, ty: Type, field: &Field, span: SourceSpan) -> Option<bool> {
		let Some(method) = self.value_method(ty, &field.name) else {
			return Some(false);
		};
		let value = self.function_value(method.function, span)?;
		let (Type::Function(required), Type::Function(actual)) =
			(field.value_type, value.value_type())
		else {
			return Some(false);
		};
		let required = self.types.function(required);
		let actual = self.types.function(actual);
		Some(
			actual
				.names
				.first()
				.is_some_and(|&name| self.text(name) == "self")
				&& actual.parameters.get(1..) == Some(&required.parameters)
				&& self.types.accepts(required.result, actual.result)
				&& self.types.accepts(required.errors, actual.errors)
				&& required.variadic == actual.variadic
				&& required.contract == actual.contract,
		)
	}
}
