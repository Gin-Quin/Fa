//! An enumeration declaration gives its members a type of their own. Each member is an
//! integer constant of that type, including in the facts and in a pattern.

use std::collections::HashSet;

use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{
	Enumeration, EnumerationId, Expression, ExpressionKind, IntegerType, Member, Type,
};
use crate::codes;
use crate::facts::Facts;
use crate::intervals::Interval;
use crate::syntax::{self, View};
use crate::values::{Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	pub fn member_name(
		&mut self,
		name: Name,
		member: Name,
		span: SourceSpan,
		names: &mut HashSet<&'tree str>,
	) -> Option<&'tree str> {
		let text = self.text(member);
		if let Some(later) = syntax::marked_name(text) {
			self.later(later, span);
			return None;
		}
		if !names.insert(text) {
			self.error(
				codes::DECLARED_TWICE,
				format!(
					"The member `{text}` is declared twice in `{}`",
					self.text(name)
				),
				span,
			);
			return None;
		}
		Some(text)
	}

	/// `Enum { … }` anywhere but in a `type` declaration: an enumeration needs a name.
	pub fn anonymous_enumeration<T>(&mut self, span: SourceSpan) -> Option<T> {
		self.error(
			codes::TYPE_MISMATCH,
			"An enumeration needs a type declaration: write `type Color = Enum { red, green }`",
			span,
		);
		None
	}

	/// `type Name = Enum { … }`: a new type, whose members have distinct names and distinct
	/// values, their positions or the integers written on every member.
	pub fn enumeration(&mut self, name: Name, items: &[usize]) -> Option<Type> {
		let mut members = Vec::with_capacity(items.len());
		let mut names = HashSet::new();
		let mut values = HashSet::new();
		let mut pinned = None;
		for &index in items {
			let span = self.span(index);
			if let View::Function { name: method, .. } = syntax::view(self.tree, index) {
				self.member_name(name, method, method.span(), &mut names)?;
				continue;
			}
			let (member, literal) = match syntax::named_argument(self.tree, index) {
				Some((name, Some(literal))) if !literal.is_negative => (name, Some(literal)),
				None if let View::Name(name) = syntax::view(self.tree, index) => (name, None),
				_ => {
					self.error(
						codes::INVALID_MEMBER_VALUE,
						"Write a member name alone or give it a non-negative integer literal",
						span,
					);
					return None;
				}
			};
			let text = self.member_name(name, member, span, &mut names)?;
			self.public_key(text, span)?;
			if pinned.is_some_and(|expected| expected != literal.is_some()) {
				self.error(
					codes::PARTLY_PINNED,
					"Give every member a value or leave them all implicit",
					span,
				);
				return None;
			}
			pinned = Some(literal.is_some());
			let value = match literal {
				Some(literal) => self.integer_literal(literal, span)?,
				None => (members.len() as i128).into(),
			};
			if !values.insert(value) {
				self.error(
					codes::DUPLICATE_MEMBER_VALUE,
					format!("Another member already has the value {value}"),
					span,
				);
				return None;
			}
			members.push(Member {
				name: text.to_owned(),
				value,
			});
		}
		if members.is_empty() {
			self.error(
				codes::TYPE_MISMATCH,
				"An enumeration needs at least one member",
				name.span(),
			);
			return None;
		}
		Some(self.types.add_enumeration(Enumeration {
			declaration: self.type_declaration(),
			name: self.text(name).to_owned(),
			members,
		}))
	}

	/// `.red`: the member of the enumeration expected here.
	pub fn implicit_member(&mut self, name: Name, span: SourceSpan, wants: Wants) -> Option<Value> {
		if let Wants::Type(ty) = wants.value()
			&& let Some(id) = self.types.enumeration_id(ty)
		{
			return self.enumeration_member(self.types.whole_enumeration(id), name, span);
		}
		let message = format!(
			"`.{}` needs an expected enumeration: write the type before the dot",
			self.text(name)
		);
		self.error(codes::INVALID_MEMBER, message, span);
		None
	}

	/// A declared member takes precedence in a property read. Only a
	/// qualified read can ask for the list of members.
	pub fn enumeration_property(
		&mut self,
		id: EnumerationId,
		name: Name,
		span: SourceSpan,
	) -> Option<Value> {
		let text = self.text(name);
		if !self
			.types
			.enumeration_members(id)
			.any(|member| member.name == text)
		{
			match text {
				"members" => return Some(self.enumeration_members(id, span)),
				"parse" => return self.parse_reference(Type::Enumeration(id), span),
				_ => {}
			}
		}
		self.enumeration_member(id, name, span)
	}

	pub fn enumeration_members(&mut self, id: EnumerationId, span: SourceSpan) -> Value {
		let item = Type::Enumeration(id);
		let members: Vec<_> = self
			.types
			.enumeration_members(id)
			.map(|member| Value::integer(member.value, item, span).expression)
			.collect();
		let length = Interval::exact(members.len() as i128);
		Value::new(ExpressionKind::Array(members), self.types.array(item), span)
			.with(Some(length), Effects::NONE)
	}

	/// A name's declaration position indexes the corresponding member,
	/// even when pinned values are sparse or written out of order.
	pub fn enumeration_position(
		&mut self,
		id: EnumerationId,
		input: &Value,
		span: SourceSpan,
	) -> ExpressionKind {
		let names = self
			.types
			.enumeration_members(id)
			.map(|member| {
				Value::new(
					ExpressionKind::String(member.name.clone()),
					Type::String,
					span,
				)
				.expression
			})
			.collect();
		let array = Value::new(
			ExpressionKind::Array(names),
			self.types.array(Type::String),
			span,
		);
		ExpressionKind::FindInArray {
			array: Box::new(array.expression),
			item: Box::new(input.expression.clone()),
		}
	}

	/// `Color.red`: the member as an integer constant of the type of its enumeration.
	pub fn enumeration_member(
		&mut self,
		id: EnumerationId,
		name: Name,
		span: SourceSpan,
	) -> Option<Value> {
		let text = self.text(name);
		let number = self
			.types
			.enumeration_members(id)
			.find(|member| member.name == text)
			.map(|member| member.value);
		if let Some(number) = number {
			let exact = self.types.enumeration_subset(id, vec![number]);
			return Some(Value::integer(number, Type::Enumeration(exact), span));
		}
		let names = self
			.types
			.enumeration_members(id)
			.map(|member| member.name.as_str())
			.collect::<Vec<_>>()
			.join(", ");
		let message = format!(
			"`{}` has no member `{text}`: choose one of {names}",
			self.types.enumeration_name(id)
		);
		self.error(codes::INVALID_MEMBER, message, span);
		None
	}

	/// `Integer(status)`: the value of the member, which must fit the integer type.
	/// A sparse enumeration can have gaps even at the ends of a narrowed interval.
	pub fn enumeration_integer(
		&mut self,
		facts: &Facts,
		value: Value,
		id: EnumerationId,
		integer: IntegerType,
		span: SourceSpan,
	) -> Option<Value> {
		let side = value.side();
		let range = Interval::of(integer);
		let mut interval = side.interval;
		if !range.contains(interval) {
			let possible = self
				.types
				.enumeration_members(id)
				.map(|member| member.value)
				.filter(|&number| side.may_equal(facts, number))
				.map(Interval::exact);
			interval = possible.reduce(Interval::hull).unwrap_or(range);
			if !range.contains(interval) {
				let message = format!(
					"A member of `{}` may not fit in `{}`: convert to a wider type like `Integer`",
					self.types.enumeration_name(id),
					integer.name(self.target)
				);
				self.error(codes::CONVERSION_TOO_NARROW, message, span);
				return None;
			}
		}
		Some(Value {
			expression: Expression {
				kind: ExpressionKind::ToInteger(Box::new(value.expression)),
				value_type: Type::Integer(integer),
				span,
			},
			interval: Some(interval),
			..value
		})
	}
}
