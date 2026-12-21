//! Each member is a nominal alternative. Its only field, when present, is its data.

use std::collections::HashSet;

use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{ExpressionKind, LocalId, ObjectId, TaggedId, Type};
use crate::codes;
use crate::syntax::{self, View, later};
use crate::values::{Effects, Value};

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
		if items.is_empty() {
			self.error(
				codes::TYPE_MISMATCH,
				"A named union needs at least one member",
				name.span(),
			);
			return None;
		}
		let mut names = HashSet::new();
		let mut members = Vec::with_capacity(items.len());
		for &index in items {
			let span = self.span(index);
			let (member, definition) = match syntax::view(self.tree, index) {
				View::Name(member) => (member, None),
				View::Assignment {
					target,
					operator: None,
					value,
				} if let View::Name(member) = syntax::view(self.tree, target) => (member, Some(value)),
				_ => {
					self.later(later("this union member", 2), span);
					return None;
				}
			};
			let text = self.member_name(name, member, span, &mut names)?;
			let data = match definition {
				Some(index)
					if matches!(
						syntax::pattern(self.tree, index),
						syntax::Pattern::Literal | syntax::Pattern::None
					) =>
				{
					self.later(later("a literal union member", 1), self.span(index));
					return None;
				}
				Some(index) => Some(self.written_type(index, false)?),
				None => None,
			};
			members.push((text.to_owned(), data));
		}
		Some(
			self.types
				.add_named_union(self.text(name), members, are_errors),
		)
	}

	pub fn union_member(
		&mut self,
		union: Type,
		index: usize,
		span: SourceSpan,
	) -> Option<TaggedId> {
		let items = self.types.members(&union);
		let (Some(name), View::Name(member)) =
			(self.types.union_name(items), syntax::view(self.tree, index))
		else {
			self.later(later("a member of this type", 1), span);
			return None;
		};
		let text = self.text(member);
		if let Some(id) = self.find_member(union, text) {
			return Some(id);
		}
		self.error(
			codes::INVALID_MEMBER,
			format!("`{name}` has no member `{text}`"),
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
		match self.types.tagged(id).data {
			Some(Type::Object(object)) if !self.types.is_tuple(object) => Some(object),
			_ => None,
		}
	}

	pub fn member_object(&mut self, id: TaggedId, span: SourceSpan) -> Option<ObjectId> {
		self.object_payload(id)
			.or_else(|| self.wrong_form(id, span))
	}

	pub fn member_argument(&mut self, id: TaggedId, span: SourceSpan) -> Option<Type> {
		match self.types.tagged(id).data {
			Some(data) if self.object_payload(id).is_none() => Some(data),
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
		let Some(data) = member.data else {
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
		if self.types.tagged(id).data.is_some() {
			return self.wrong_form(id, span);
		}
		Some(Value::tag(id, None, span))
	}

	fn wrong_form<T>(&mut self, id: TaggedId, span: SourceSpan) -> Option<T> {
		let member = self.types.tagged(id);
		let tag = member.tag();
		let (code, message) = match member.data {
			None => (
				codes::TAKES_NO_DATA,
				format!("This member takes no data: write `{tag}`"),
			),
			Some(_) if self.object_payload(id).is_some() => (
				codes::NEEDS_BRACES,
				format!("Give the fields in braces: write `{tag} {{ … }}`"),
			),
			Some(data) => (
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

impl Value {
	pub fn tag(id: TaggedId, data: Option<Value>, span: SourceSpan) -> Self {
		let effects = data.as_ref().map_or(Effects::NONE, |value| value.effects);
		let kind = ExpressionKind::Tag(id, data.map(|value| Box::new(value.expression)));
		Self::new(kind, Type::Tagged(id), span).with(None, effects)
	}
}
