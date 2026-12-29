//! The constants that generic parameters receive. Fold integer arithmetic in the
//! caller and read the parameter constraint in the defining module.

use std::rc::Rc;

use fa_parser::{Name, SourceSpan};

use super::{Argument, Context};
use crate::check::Checker;
use crate::checked::{IntegerBase, Type};
use crate::codes;
use crate::compile_time::{Constant, Data};
use crate::constants::ConstantError;
use crate::identity::identity;
use crate::syntax::{self, View};
use crate::values::{Value, Wants};

impl<'tree> Checker<'tree> {
	/// The constant that a generic parameter received.
	pub(crate) fn bound_constant(&self, text: &str) -> Option<Rc<Constant>> {
		match self.binding(text)? {
			Argument::Constant(constant) => Some(constant.clone()),
			_ => None,
		}
	}

	/// The constants that the generic parameters around the code received.
	pub(crate) fn bound_constants(&self) -> impl Iterator<Item = (Name, &Rc<Constant>)> {
		let bound = self.generics.active.0.iter();
		bound.filter_map(|(name, argument)| match argument {
			Argument::Constant(constant) => Some((*name, constant)),
			_ => None,
		})
	}

	/// Names the turn of an `@for` and the generic arguments of this code, which is checked again
	/// for each of them.
	pub(crate) fn context_identity(&self) -> u64 {
		let arguments = self.generics.active.0.iter().map(|(_, argument)| argument);
		identity((self.modules.turn(), self.arguments_identity(arguments)))
	}

	pub fn bound_keys(&mut self, index: usize) -> Option<usize> {
		let View::Name(name) = syntax::view(self.tree, index) else {
			return None;
		};
		let constant = self.constant_named(self.text(name))??;
		let (Type::Fields(id), Data::Flags(bits)) = (constant.ty, &constant.data) else {
			return None;
		};
		self.generics.keys.get(&(id, *bits)).copied()
	}

	/// The type functions read the keys of a constant where the source writes them.
	pub(crate) fn keep_keys(&mut self, constant: &Constant, index: usize) {
		if let (Type::Fields(id), Data::Flags(bits)) = (constant.ty, &constant.data)
			&& syntax::key_set(self.tree, index)
		{
			self.generics.keys.entry((id, *bits)).or_insert(index);
		}
	}

	/// Arithmetic inside a composite argument follows the same rules as
	/// an integer argument. Its destination still checks the final range.
	pub(crate) fn constant_number(&mut self, index: usize, wants: Wants) -> Option<Option<Value>> {
		let span = self.span(index);
		let ty = match wants.value() {
			Wants::Type(Type::Integer(ty)) => ty,
			_ => self.integer(),
		};
		let number = self.constant_expression(index, ty.base).ok()?.value;
		let literal = if ty.base.is_wide() {
			ty
		} else {
			if self.default_integer(number, span).is_none() {
				return Some(None);
			}
			self.integer()
		};
		let ty = Type::Integer(literal);
		Some(Some(Value::integer_literal(number, ty, span)))
	}

	pub(super) fn constant_type(&mut self, index: usize) -> Option<Type> {
		let ty = self.written_type(index, false)?;
		if self.exact_constant_type(ty) {
			return Some(ty);
		}
		self.inexact_constant(self.span(index))
	}

	fn inexact_constant<T>(&mut self, span: SourceSpan) -> Option<T> {
		self.error(
			codes::GENERIC_KIND,
			"A constant parameter needs a type with exact, comparable values",
			span,
		);
		None
	}

	fn exact_constant_type(&self, ty: Type) -> bool {
		match ty {
			Type::Boolean
			| Type::BooleanLiteral(_)
			| Type::Integer(_)
			| Type::String
			| Type::Literal(_)
			| Type::Enumeration(_)
			| Type::Fields(_) => true,
			Type::Array(id) => self.exact_constant_type(self.types.item_type(id)),
			Type::Object(id) => self
				.types
				.fields(id)
				.iter()
				.all(|field| self.exact_constant_type(field.value_type)),
			_ => false,
		}
	}

	pub(super) fn constant_argument(
		&mut self,
		name: Name,
		index: usize,
		bound: Option<usize>,
		caller: Option<&Context>,
	) -> Option<Argument> {
		let expected = match bound {
			Some(bound) => Some(self.constant_type(bound)?),
			None => None,
		};
		let read = |checker: &mut Self| checker.read_constant(name, index, expected);
		let constant = match caller {
			Some(caller) => self.in_context(caller.clone(), read),
			None => read(self),
		}?;
		if !self.exact_constant_type(constant.ty) {
			return self.inexact_constant(self.span(index));
		}
		Some(Argument::Constant(constant))
	}

	pub(super) fn read_constant(
		&mut self,
		name: Name,
		index: usize,
		expected: Option<Type>,
	) -> Option<Rc<Constant>> {
		let span = self.span(index);
		let hint = if let Some(Type::Integer(range)) = expected {
			range.base
		} else {
			IntegerBase::Integer
		};
		let whole = Type::Integer(hint.whole(self.target));
		if let Ok(number) = self.constant_expression(index, hint) {
			let number = number.value;
			if expected.is_none() {
				self.default_integer(number, span)?;
			}
			return Some(Rc::new(Constant {
				ty: whole,
				data: Data::Integer(number),
			}));
		}
		// The bound of the parameter explains itself what it refuses.
		let expected = expected.filter(|ty| !matches!(ty, Type::Integer(_)));
		let wants = expected.map_or(Wants::Value, Wants::Type);
		match self.constant_at(index, wants) {
			Ok(constant) => {
				return Some(match constant.ty {
					Type::Integer(_) => Rc::new(Constant {
						ty: whole,
						data: constant.data.clone(),
					}),
					_ => constant,
				});
			}
			Err(ConstantError::Reported) => return None,
			Err(ConstantError::Invalid) => {}
		}
		self.error(
			codes::GENERIC_CONSTANT,
			format!("`{}` needs a compile-time constant", self.text(name)),
			span,
		);
		None
	}
}
