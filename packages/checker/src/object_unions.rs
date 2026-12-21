//! Anonymous alternatives are selected by the checker, while fields still
//! have literal types. The engines only see the selected alternative.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ExpressionKind, Field, Kind, ObjectId, Type, Types};
use crate::codes;
use crate::intervals::Interval;
use crate::syntax::{self, Member, View};
use crate::values::{Value, Wants};

impl Types {
	pub fn object_alternatives(&self, value_type: Type) -> impl Iterator<Item = ObjectId> + '_ {
		let items = match value_type {
			Type::Union(union) => self.alternatives(union),
			_ => &[],
		};
		items.iter().filter_map(|&item| match item {
			Type::Object(id) if !self.is_tuple(id) => Some(id),
			_ => None,
		})
	}

	pub fn has_object_choice(&self, value_type: Type) -> bool {
		self.object_alternatives(value_type).nth(1).is_some()
	}

	pub(crate) fn distinguish_objects(&self, first: ObjectId, second: ObjectId) -> bool {
		let (first, second) = (self.fields(first), self.fields(second));
		let distinct = |left: &[Field], right: &[Field]| {
			left.iter().any(|field| {
				!field.value_type.may_be_none() && Field::find(right, &field.name).is_none()
			})
		};
		if distinct(first, second) && distinct(second, first) {
			return true;
		}
		first.iter().any(|field| {
			let Some((_, other)) = Field::find(second, &field.name) else {
				return false;
			};
			let left = self.members(&field.value_type);
			let right = self.members(&other.value_type);
			left.iter()
				.chain(right)
				.all(|item| matches!(item, Type::Literal(_)))
				&& left.iter().all(|item| !right.contains(item))
		})
	}
}

impl Checker<'_> {
	/// Choose the context for an unqualified literal before checking its fields.
	/// Looking only at names and literal text keeps evaluation in source order.
	pub fn expected_object(&self, wants: Wants, members: &[usize]) -> Option<ObjectId> {
		let Wants::Type(expected) = wants.value() else {
			return None;
		};
		if !self.types.has_object_choice(expected) {
			return match self.wanted(wants, Kind::Object) {
				Wants::Type(Type::Object(id)) if !self.types.is_tuple(id) => Some(id),
				_ => None,
			};
		}
		let mut possible = self.types.object_alternatives(expected).filter(|&id| {
			let fields = self.types.fields(id);
			members.iter().all(|&member| {
				let Member::Field { name, value, .. } = syntax::member(self.tree, member) else {
					return true;
				};
				let Some((_, field)) = Field::find(fields, self.text(name)) else {
					return false;
				};
				if let Some(index) = value
					&& let View::String(text) = syntax::view(self.tree, index)
				{
					return self
						.types
						.members(&field.value_type)
						.iter()
						.any(|&item| match item {
							Type::Literal(literal) => self.types.literal(literal) == text,
							Type::String => true,
							_ => false,
						});
				}
				true
			})
		});
		let only = possible.next()?;
		possible.next().is_none().then_some(only)
	}

	/// A structural conversion into a union must choose exactly one record.
	pub fn check_object_choice(&mut self, expected: Type, given: Type, span: SourceSpan) -> bool {
		if !self.types.has_object_choice(expected) {
			return true;
		}
		let ambiguous = self.types.members(&given).iter().any(|&source| {
			self.types
				.object_alternatives(expected)
				.filter(|&id| self.types.accepts(Type::Object(id), source))
				.nth(1)
				.is_some()
		});
		if ambiguous {
			self.error(
				codes::AMBIGUOUS_OBJECT,
				"This value fits several object alternatives. Bind it to the intended member type first",
				span,
			);
		}
		!ambiguous
	}

	/// Keep the selected destination through a return, an argument or a nested
	/// literal even when two alternatives erase to the same record layout.
	pub fn object_alternative(&self, value: Value, expected: Type) -> Value {
		let Type::Union(union) = expected else {
			return value;
		};
		if !self.types.has_object_choice(expected) || !matches!(value.value_type(), Type::Object(_))
		{
			return value;
		}
		let Some(Type::Object(id)) = self.types.alternative_for(expected, value.value_type())
		else {
			return value;
		};
		if self.types.is_tuple(id) {
			return value;
		}
		let position = self.position(union, Type::Object(id));
		let span = value.span();
		let kind = ExpressionKind::ObjectAlternative(id, Box::new(value.expression));
		Value::new(kind, expected, span).with(Some(Interval::exact(position)), value.effects)
	}
}
