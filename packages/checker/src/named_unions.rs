//! Each member is a nominal alternative. Its only field, when present, is its data.

use std::collections::HashSet;

use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{
	Expression, ExpressionKind, IntegerType, LocalId, ObjectId, Payload, TaggedId, Type,
};
use crate::codes;
use crate::errors::ErrorMember;
use crate::scopes::{Body, ReturnRule};
use crate::syntax::{self, View};
use crate::values::{Effects, Value, Wants};

impl Checker<'_> {
	pub fn anonymous_union<T>(&mut self, span: SourceSpan) -> Option<T> {
		self.error(
			codes::TYPE_MISMATCH,
			"A named union needs a type declaration: write `type Shape = Union { Circle, Point }`",
			span,
		);
		None
	}

	pub fn named_union(&mut self, name: Name, items: &[usize], are_errors: bool) -> Option<Type> {
		let late = are_errors && self.error_types.all.is_some();
		let mut shape = Vec::new();
		let mut names = HashSet::new();
		let mut members = Vec::with_capacity(items.len());
		for &index in items {
			let span = self.span(index);
			if let View::Function { name: method, .. } = syntax::view(self.tree, index) {
				self.member_name(name, method, method.span(), &mut names)?;
				continue;
			}
			let (member, definition) = match syntax::view(self.tree, index) {
				View::Name(member) => (member, None),
				View::Assignment {
					target,
					operator: None,
					value,
				} if let View::Name(member) = syntax::view(self.tree, target) => (member, Some(value)),
				View::Later(later, _) => {
					self.later(later, span);
					return None;
				}
				_ => {
					self.error(
						codes::TYPE_MISMATCH,
						"Write a union member as a name or give its payload with `=`, as in `Found = String`",
						span,
					);
					return None;
				}
			};
			let text = self.member_name(name, member, span, &mut names)?;
			self.public_key(text, span)?;
			let payload = match definition {
				Some(index)
					if matches!(
						syntax::pattern(self.tree, syntax::ungrouped(self.tree, index)),
						syntax::Pattern::Literal | syntax::Pattern::None
					) =>
				{
					let literal = self.member_literal(index)?;
					if let Some((other, _)) = members.iter().find(
						|(_, data)| matches!(data, Some(Payload::Literal(value)) if same_literal(value, &literal)),
					) {
						self.error(
							codes::DUPLICATE_LITERAL,
							format!(
								"Members `{other}` and `{text}` accept the same literal: choose a different value"
							),
							member.span(),
						);
						return None;
					}
					Some(Payload::Literal(Box::new(literal)))
				}
				Some(index) => {
					let written = syntax::ungrouped(self.tree, index);
					if let View::Object(fields) = syntax::view(self.tree, written) {
						let id = self
							.nested(self.span(index), 1, |checker| checker.payload_type(fields))?;
						Some(Payload::Record(id))
					} else {
						Some(Payload::Typed(self.written_type(index, false)?))
					}
				}
				None => None,
			};
			if are_errors
				&& let Some(data) = &payload
				&& self.types.ownership(data.data()) == crate::checked::Category::Unique
			{
				self.error(
					codes::UNIQUE_ERROR,
					format!(
						"The payload of `{text}` owns a unique value. Store a description of the resource in the error"
					),
					definition.map_or(span, |index| self.span(index)),
				);
			}
			if late {
				shape.push(ErrorMember {
					name: member,
					literal: definition.filter(|_| matches!(payload, Some(Payload::Literal(_)))),
					carries_function: payload
						.as_ref()
						.is_some_and(|data| self.contains_function(data.data())),
				});
			}
			members.push((text.to_owned(), payload));
		}
		if members.is_empty() {
			self.error(
				codes::TYPE_MISMATCH,
				"A named union needs at least one member",
				name.span(),
			);
			return None;
		}
		if late {
			self.late_error(name, members, shape)
		} else {
			Some(
				self.types
					.add_named_union(self.text(name), members, are_errors),
			)
		}
	}

	/// Check a literal with the ordinary rules for this target. Its data keeps
	/// the exact type for a branch that binds it.
	pub(crate) fn member_literal(&mut self, index: usize) -> Option<Expression> {
		let mut body = Body::new(ReturnRule::FieldDefault);
		let mut literal = self.value(&mut body, index, Wants::Value)?.expression;
		literal.value_type = match &literal.kind {
			ExpressionKind::String(text) => self.types.add_literal(text),
			ExpressionKind::Boolean(value) => Type::BooleanLiteral(*value),
			ExpressionKind::Float(bits) => Type::float_literal(f64::from_bits(*bits)),
			ExpressionKind::Integer(number) => Type::Integer(IntegerType {
				minimum: *number,
				maximum: *number,
				..self.integer()
			}),
			_ => literal.value_type,
		};
		Some(literal)
	}

	/// Keep an ordinary alternative when it accepts the literal. Otherwise
	/// only a unique matching member can supply a tag.
	pub fn tagged_literal(&self, value: Value, expected: Type) -> Value {
		let mut matching = self.types.members(&expected).iter().filter_map(|&item| {
			let Type::Tagged(id) = item else { return None };
			let literal = self.types.tagged(id).literal()?;
			same_literal(literal, &value.expression).then_some(id)
		});
		if let Some(id) = matching.next()
			&& matching.next().is_none()
			&& !self.types.accepts(expected, value.value_type())
		{
			let span = value.span();
			return Value::tag(id, Some(value), span);
		}
		value
	}

	pub fn union_member(
		&mut self,
		union: Type,
		index: usize,
		span: SourceSpan,
	) -> Option<TaggedId> {
		let owner = self
			.types
			.union_owner(union)
			.and_then(|ty| self.types.union_name(self.types.members(&ty)));
		let (Some(_), View::Name(member)) = (owner, syntax::view(self.tree, index)) else {
			let owner = self.type_name(union);
			self.error(
				codes::INVALID_MEMBER,
				format!(
					"`{owner}` has no member types. Use the name of an enumeration, a named union or an error type"
				),
				span,
			);
			return None;
		};
		let text = self.text(member);
		if let Some(id) = self.find_member(union, text) {
			return Some(id);
		}
		self.error(
			codes::INVALID_MEMBER,
			format!("`{}` has no member `{text}`", self.type_name(union)),
			span,
		);
		None
	}

	pub fn find_member(&self, union: Type, name: &str) -> Option<TaggedId> {
		self.types
			.members(&union)
			.iter()
			.find_map(|&item| match item {
				Type::Tagged(id) if self.types.tagged(id).name == name => Some(id),
				_ => None,
			})
	}

	/// Construction always names the member, even when it is the only alternative.
	pub fn constructor_type(&mut self, index: usize) -> Option<Type> {
		let value_type = self.written_type(index, false)?;
		if let Type::Tagged(id) = value_type
			&& !self.types.tagged(id).union_name.is_empty()
			&& !matches!(syntax::view(self.tree, index), View::Access(_))
		{
			return self.wrong_form(id, self.span(index));
		}
		Some(value_type)
	}

	pub fn object_payload(&self, id: TaggedId) -> Option<ObjectId> {
		match self.types.tagged(id).data() {
			Some(Type::Object(object)) if !self.types.is_tuple(object) => Some(object),
			_ => None,
		}
	}

	/// A value that code can change from the inside: its fields or elements.
	pub(crate) fn has_places(&self, ty: Type) -> bool {
		match ty {
			Type::Object(_) | Type::Array(_) | Type::Table(_) | Type::Union(_) => true,
			Type::Tagged(id) => self.object_payload(id).is_some(),
			_ => false,
		}
	}

	pub fn member_object(&mut self, id: TaggedId, span: SourceSpan) -> Option<ObjectId> {
		self.object_payload(id)
			.or_else(|| self.wrong_form(id, span))
	}

	pub fn member_argument(&mut self, id: TaggedId, span: SourceSpan) -> Option<Type> {
		match self.types.tagged(id).payload {
			Some(Payload::Typed(data)) => Some(data),
			_ => self.wrong_form(id, span),
		}
	}

	pub fn bound_member(
		&mut self,
		local: LocalId,
		id: TaggedId,
		span: SourceSpan,
	) -> Option<Value> {
		let member = self.types.tagged(id);
		let Some(data) = member.data() else {
			self.error(
				codes::TYPE_MISMATCH,
				format!(
					"`{}` has no data to bind: remove `as` and the name",
					member.tag()
				),
				span,
			);
			return None;
		};
		let value = Value::new(ExpressionKind::Local(local), Type::Tagged(id), span);
		Some(if self.object_payload(id).is_some() {
			value
		} else {
			value.field(0, data)
		})
	}

	pub fn bare_member(&mut self, id: TaggedId, span: SourceSpan) -> Option<Value> {
		let data = match &self.types.tagged(id).payload {
			None => None,
			Some(Payload::Literal(literal)) => {
				Some(Value::new(literal.kind.clone(), literal.value_type, span))
			}
			Some(Payload::Typed(_) | Payload::Record(_)) => return self.wrong_form(id, span),
		};
		Some(Value::tag(id, data, span))
	}

	fn wrong_form<T>(&mut self, id: TaggedId, span: SourceSpan) -> Option<T> {
		let member = self.types.tagged(id);
		let tag = member.tag();
		let (code, message) = match member.payload {
			None | Some(Payload::Literal(_)) => (
				codes::TAKES_NO_DATA,
				format!("This member takes no data: write `{tag}`"),
			),
			Some(Payload::Record(_)) => (
				codes::NEEDS_BRACES,
				format!("Give the fields in braces: write `{tag} {{ … }}`"),
			),
			Some(Payload::Typed(data)) => (
				codes::NEEDS_ARGUMENT,
				format!(
					"Give {} in parentheses: write `{tag}(…)`",
					self.describe(data)
				),
			),
		};
		self.error(code, message, span);
		None
	}

	/// A member used as an object selects its data before the ordinary object operation.
	pub fn object_data(&self, value: Value) -> Value {
		if let Type::Tagged(id) = value.value_type()
			&& let Some(object) = self.object_payload(id)
		{
			return value.field(0, Type::Object(object));
		}
		value
	}
}

/// Literal identity ignores spelling, source positions and the sign of a floating zero.
fn same_literal(literal: &Expression, other: &Expression) -> bool {
	use ExpressionKind::*;
	match (&literal.kind, &other.kind) {
		(String(a), String(b)) => a == b,
		(String(_), _) => literal.value_type == other.value_type,
		(Integer(a), Integer(b)) if matches!(other.value_type, Type::Integer(_)) => a == b,
		(BigInt(a), BigInt(b)) => a == b,
		(Float(a), Float(b)) => f64::from_bits(*a) == f64::from_bits(*b),
		(Boolean(a), Boolean(b)) => a == b,
		(ToPercentage(a), ToPercentage(b)) => {
			let percentage = |value: &Expression| match value.kind {
				Integer(number) => Some(number.as_f64() / 100.0),
				Float(bits) => Some(f64::from_bits(bits) / 100.0),
				_ => Option::None,
			};
			percentage(a) == percentage(b)
		}
		(None, None) => true,
		_ => false,
	}
}

impl Value {
	pub fn tag(id: TaggedId, data: Option<Value>, span: SourceSpan) -> Self {
		let effects = data.as_ref().map_or(Effects::NONE, |value| value.effects);
		let kind = ExpressionKind::Tag(id, data.map(|value| Box::new(value.expression)));
		Self::new(kind, Type::Tagged(id), span).with(None, effects)
	}
}
