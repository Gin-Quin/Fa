//! Closed values are stored by type and data, independently of source spans.
//! Fold integer arithmetic in the caller and read the parameter constraint
//! in the defining module. Record parts are canonicalized in field order.

use fa_parser::{Name, SourceSpan};

use super::{Argument, Context};
use crate::check::Checker;
use crate::checked::{Expression, ExpressionKind, Integer, IntegerBase, ObjectPart, Type, Types};
use crate::codes;
use crate::identity::identity;
use crate::intervals::Interval;
use crate::scopes::{Body, ReturnRule};
use crate::syntax::{self, View};
use crate::values::{Effects, Value, Wants};

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct Constant {
	ty: Type,
	data: Data,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Data {
	Integer(Integer),
	Boolean(bool),
	String(String),
	Flags(u128),
	Array(Vec<Constant>),
	Object(Vec<Constant>),
}

impl Constant {
	pub(super) fn spelling(&self) -> String {
		match &self.data {
			Data::Integer(n) => n.to_string(),
			Data::Boolean(b) => b.to_string(),
			Data::String(s) => format!("{s:?}"),
			Data::Flags(bits) => bits.to_string(),
			Data::Array(items) | Data::Object(items) => format!(
				"[{}]",
				items
					.iter()
					.map(Self::spelling)
					.collect::<Vec<_>>()
					.join(",")
			),
		}
	}

	pub(super) fn identity(&self, types: &Types) -> u64 {
		let parts =
			|items: &[Self]| -> Vec<_> { items.iter().map(|item| item.identity(types)).collect() };
		let ty = types.identity(self.ty);
		match &self.data {
			Data::Array(items) | Data::Object(items) => identity((ty, parts(items))),
			value => identity((ty, value)),
		}
	}

	fn read(value: &Expression) -> Option<Self> {
		let ty = value.value_type;
		let data = match &value.kind {
			ExpressionKind::Integer(number) => Data::Integer(*number),
			ExpressionKind::Boolean(value) => Data::Boolean(*value),
			ExpressionKind::String(text) => Data::String(text.clone()),
			ExpressionKind::Flags(bits) => Data::Flags(*bits),
			ExpressionKind::Array(items) => {
				Data::Array(items.iter().map(Self::read).collect::<Option<_>>()?)
			}
			ExpressionKind::Object(parts) => {
				let mut fields = vec![None; parts.len()];
				for part in parts {
					let ObjectPart::Value(position, field) = part else {
						return None;
					};
					*fields.get_mut(*position)? = Some(Self::read(field)?);
				}
				Data::Object(fields.into_iter().collect::<Option<_>>()?)
			}
			_ => return None,
		};
		Some(Self { ty, data })
	}

	fn value(&self, span: SourceSpan) -> Value {
		match &self.data {
			Data::Integer(number) => Value::integer(*number, self.ty, span),
			Data::Boolean(value) => Value::new(ExpressionKind::Boolean(*value), self.ty, span)
				.with(Some(Interval::exact(i128::from(*value))), Effects::NONE),
			Data::String(text) => Value::new(ExpressionKind::String(text.clone()), self.ty, span)
				.with(Some(Interval::units(text)), Effects::NONE),
			Data::Flags(bits) => Value::new(ExpressionKind::Flags(*bits), self.ty, span),
			Data::Array(items) => {
				let elements = items
					.iter()
					.map(|item| item.value(span).expression)
					.collect();
				Value::new(ExpressionKind::Array(elements), self.ty, span)
					.with(Some(Interval::exact(items.len() as i128)), Effects::NONE)
			}
			Data::Object(fields) => {
				let parts = fields
					.iter()
					.enumerate()
					.map(|(i, field)| ObjectPart::Value(i, field.value(span).expression))
					.collect();
				Value::new(ExpressionKind::Object(parts), self.ty, span)
			}
		}
	}

	pub(super) fn matches(&self, checker: &Checker, expected: Type) -> bool {
		if let (Data::Integer(number), Type::Integer(_), Type::Integer(required)) =
			(&self.data, self.ty, expected)
		{
			return Interval::of(required).contains(Interval::exact(*number));
		}
		checker.types.accepts(expected, self.ty)
	}
}

impl Checker<'_> {
	pub fn bound_integer(&self, text: &str) -> Option<Integer> {
		match self.binding(text)? {
			Argument::Constant(Constant {
				ty: Type::Integer(_),
				data: Data::Integer(value),
			}) => Some(*value),
			_ => None,
		}
	}

	pub fn bound_value(&self, text: &str, span: SourceSpan) -> Option<Value> {
		match self.binding(text)? {
			Argument::Constant(constant) => Some(constant.value(span)),
			_ => None,
		}
	}

	pub fn bound_keys(&self, index: usize) -> Option<usize> {
		let View::Name(name) = syntax::view(self.tree, index) else {
			return None;
		};
		let Argument::Constant(Constant {
			ty: Type::Fields(id),
			data: Data::Flags(bits),
		}) = self.binding(self.text(name))?
		else {
			return None;
		};
		self.generics.keys.get(&(*id, *bits)).copied()
	}

	/// Arithmetic inside a composite argument follows the same rules as
	/// an integer argument. Its destination still checks the final range.
	pub(crate) fn constant_number(&mut self, index: usize, wants: Wants) -> Option<Value> {
		let span = self.span(index);
		let ty = match wants.value() {
			Wants::Type(Type::Integer(ty)) => ty,
			_ => self.integer(),
		};
		let number = self.constant_integer(index, ty.base).ok()?;
		let literal = if ty.base.is_wide() {
			ty
		} else {
			self.default_integer(number, span)?;
			self.integer()
		};
		Some(Value::integer_literal(number, Type::Integer(literal), span))
	}

	pub(super) fn constant_type(&mut self, index: usize) -> Option<Type> {
		let ty = self.written_type(index, false)?;
		if self.exact_constant_type(ty) {
			return Some(ty);
		}
		self.error(
			codes::GENERIC_KIND,
			"A constant parameter needs a type with exact, comparable values",
			self.span(index),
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
		if let Some(caller) = caller {
			self.in_context(caller.clone(), read)
		} else {
			read(self)
		}
	}

	fn read_constant(
		&mut self,
		name: Name,
		index: usize,
		expected: Option<Type>,
	) -> Option<Argument> {
		let span = self.span(index);
		let hint = if let Some(Type::Integer(range)) = expected {
			range.base
		} else {
			IntegerBase::Integer
		};
		if let Ok(number) = self.constant_integer(index, hint) {
			if expected.is_none() {
				self.default_integer(number, span)?;
			}
			let ty = Type::Integer(hint.whole(self.target));
			return Some(Argument::Constant(Constant {
				ty,
				data: Data::Integer(number),
			}));
		}
		if let View::Name(name) = syntax::view(self.tree, index)
			&& let Some(Argument::Constant(value)) = self.binding(self.text(name))
		{
			return Some(Argument::Constant(value.clone()));
		}
		if matches!(
			syntax::view(self.tree, index),
			View::Boolean(_)
				| View::Not(_)
				| View::Logic { .. }
				| View::Comparison { .. }
				| View::Is { .. }
				| View::String(_)
				| View::Access(_)
				| View::List(_)
				| View::Object(_)
				| View::Tuple { .. }
				| View::TypedObject { .. }
		) {
			let start = self.diagnostics.len();
			let mut body = Body::new(ReturnRule::Constant);
			let wants = expected.map_or(Wants::Value, Wants::Type);
			if let Some(value) = self.value(&mut body, index, wants)
				&& let Some(literal) = Constant::read(&value.expression)
			{
				if let (Type::Fields(id), Data::Flags(bits)) = (literal.ty, &literal.data) {
					self.generics.keys.entry((id, *bits)).or_insert(index);
				}
				return Some(Argument::Constant(literal));
			}
			if self.diagnostics[start..].iter().any(|diagnostic| {
				diagnostic.is_error() && diagnostic.code != Some(codes::UNDECLARED)
			}) {
				return None;
			}
			self.diagnostics.truncate(start);
		}
		self.error(
			codes::GENERIC_CONSTANT,
			format!("`{}` needs a compile-time constant", self.text(name)),
			span,
		);
		None
	}
}
