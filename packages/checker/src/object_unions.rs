//! Anonymous alternatives are selected by the checker, while fields still
//! have literal types. The engines only see the selected alternative.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	ExpressionKind, Field, FieldChoice, Kind, LocalId, ObjectId, SharedField, Type, Types, UnionId,
	UnionSource,
};
use crate::codes;
use crate::facts::{Condition, Side};
use crate::intervals::Interval;
use crate::scopes::Body;
use crate::syntax::{self, Member, View};
use crate::values::{Value, Wants};

pub(crate) fn literal_type(item: Type) -> bool {
	match item {
		Type::Integer(integer) => integer.minimum == integer.maximum,
		Type::Literal(_) | Type::FloatLiteral(_) | Type::BooleanLiteral(_) => true,
		_ => false,
	}
}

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

	/// Distinct written behavior survives a join even with identical fields.
	/// A structural conversion to a single destination still uses accepts.
	pub(crate) fn distinct_origins(&self, first: ObjectId, second: ObjectId) -> bool {
		first != second
			&& self.object_owner(first).is_some()
			&& self.object_owner(second).is_some()
			&& self.fields(first).len() == self.fields(second).len()
			&& self.fields(first).iter().all(|field| {
				Field::find(self.fields(second), &field.name)
					.is_some_and(|(_, other)| field.value_type == other.value_type)
			})
	}

	pub(crate) fn distinguish_objects(&self, first: ObjectId, second: ObjectId) -> bool {
		let is_element = |id| self.is_element(Type::Object(id));
		if self.distinct_origins(first, second)
			|| first != second && (is_element(first) || is_element(second))
		{
			return true;
		}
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
			left.iter().chain(right).all(|&item| literal_type(item))
				&& left
					.iter()
					.all(|&item| !self.accepts(other.value_type, item))
		})
	}
}

impl<'tree> Checker<'tree> {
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
				let Some(index) = value else { return true };
				let items = self.types.members(&field.value_type);
				match syntax::view(self.tree, index) {
					View::String(text) => items.iter().any(|&item| match item {
						Type::Literal(literal) => self.types.literal(literal) == text,
						Type::String => true,
						_ => false,
					}),
					View::Boolean(value) => {
						items.contains(&Type::Boolean)
							|| items.contains(&Type::BooleanLiteral(value))
					}
					View::Float(value) if items.iter().copied().all(literal_type) => {
						items.contains(&Type::float_literal(value))
					}
					View::Integer(literal) if items.iter().copied().all(literal_type) => {
						let number = crate::expressions::signed(literal);
						items.iter().any(
							|item| matches!(item, Type::Integer(integer) if integer.minimum == number),
						)
					}
					_ => true,
				}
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
			source != Type::Never
				&& !self.types.members(&expected).contains(&source)
				&& self
					.types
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

impl FieldChoice {
	fn value_type(self, types: &Types) -> Type {
		types.fields(self.object)[self.field].value_type
	}
}

impl SharedField {
	pub(crate) fn has_one_type(&self, types: &Types) -> bool {
		let first = self.choices[0].value_type(types);
		self.choices
			.iter()
			.all(|choice| choice.value_type(types) == first)
	}
}

/// The tag at the time of the read. Updates to the source change the place,
/// while a saved discriminator continues to describe the previous value.
#[derive(Clone, Debug)]
pub struct Discriminant {
	field: SharedField,
	union: UnionId,
	side: Side,
}

impl Discriminant {
	/// A literal discriminant describes its owner's position. If the
	/// alternative accepts several literals, the test can still fail there.
	pub fn holds(&self, checker: &Checker, literal: Type) -> Option<Condition> {
		let choices: Vec<_> = self
			.field
			.choices
			.iter()
			.filter(|choice| {
				checker
					.types
					.accepts(choice.value_type(&checker.types), literal)
			})
			.collect();
		crate::membership::any(&choices, &|choice| {
			let field = choice.value_type(&checker.types);
			let member = self
				.side
				.at_position(checker.position(self.union, choice.member));
			if literal == field {
				Some(member)
			} else {
				let test = Condition::holds(Side::within(Interval::of_type(Type::Boolean)?));
				Some(Condition::And(Box::new(member), Box::new(test)))
			}
		})
	}
}

impl<'tree> Checker<'tree> {
	pub fn shared_field(&self, value_type: Type, name: &str) -> Option<SharedField> {
		let Type::Union(union) = value_type else {
			return None;
		};
		let choices = self
			.types
			.alternatives(union)
			.iter()
			.map(|&member| {
				let object = match member {
					// Each component computes its properties by its own functions.
					_ if self.types.is_element(member) => return None,
					Type::Object(id) if !self.types.is_tuple(id) => id,
					Type::Tagged(id) => self.types.object_payload(id)?,
					_ => return None,
				};
				let (field, _) = Field::find(self.types.fields(object), name)?;
				Some(FieldChoice {
					member,
					object,
					field,
				})
			})
			.collect::<Option<_>>()?;
		Some(SharedField {
			name: name.to_owned(),
			choices,
		})
	}

	pub fn narrow_before_write(&mut self, span: SourceSpan) {
		self.error(
			codes::NEEDS_NARROWING,
			"This field has different types across the alternatives. Narrow the object before writing it",
			span,
		);
	}

	pub fn read_shared_field(
		&mut self,
		body: &mut Body<'tree>,
		object: Value,
		field: SharedField,
		span: SourceSpan,
	) -> Option<Value> {
		let Type::Union(union) = object.value_type() else {
			return None;
		};
		let field_types: Vec<_> = field
			.choices
			.iter()
			.map(|choice| choice.value_type(&self.types))
			.collect();

		let result = self.union(field_types, UnionSource::Join, span)?;
		let untagged = field
			.choices
			.iter()
			.filter(|choice| matches!(choice.member, Type::Object(_)))
			.count();
		let members = self.types.members(&result);
		let same_storage = members.iter().all(|item| matches!(item, Type::Literal(_)))
			|| self.types.only_float_literals(result)
			|| result == Type::Boolean;
		let source = object
			.narrowed_from
			.as_deref()
			.copied()
			.unwrap_or((union, object.side()));
		let boolean = result == Type::Boolean
			&& field
				.choices
				.iter()
				.all(|choice| matches!(choice.value_type(&self.types), Type::BooleanLiteral(_)));
		let discriminant = ((boolean
			|| (members.iter().copied().all(literal_type) && matches!(result, Type::Union(_))))
			&& source.1.origin.is_some())
		.then(|| {
			Box::new(Discriminant {
				field: field.clone(),
				union: source.0,
				side: source.1,
			})
		});
		let mut value = if untagged != 1 && (field.has_one_type(&self.types) || same_storage) {
			let kind = ExpressionKind::SharedField {
				object: Box::new(object.expression),
				field,
			};
			Value::new(kind, result, span).with(None, object.effects)
		} else {
			// Different field types require a store into the join on each path.
			// Evaluate the receiver once, even when it came from a call.
			self.held(body, object, span, |checker, body, local| {
				let choices = field
					.choices
					.iter()
					.map(|choice| {
						let subject = Value::new(ExpressionKind::Local(local), choice.member, span);
						let data = checker.object_data(subject);
						let value = checker.field_at(data, choice.object, choice.field, span);
						(choice.member, value)
					})
					.collect();
				checker.select_alternative(body, local, choices, result, span)
			})?
		};
		if boolean && let Some(field) = &discriminant {
			value.condition = field.holds(self, Type::BooleanLiteral(true));
		}
		value.discriminant = discriminant;
		Some(value)
	}

	/// A shared member or rest pattern can produce a different value in
	/// each alternative. Convert the selected value to the joined type.
	pub fn select_alternative(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		choices: Vec<(Type, Value)>,
		result: Type,
		span: SourceSpan,
	) -> Option<Value> {
		self.nested(span, choices.len(), |checker| {
			let mut selected = None;
			for (member, value) in choices.into_iter().rev() {
				let value = checker.record_store(body, value, result)?;
				selected = Some(if let Some(other) = selected {
					let test = checker.alternative_test(body, local, member, span)?;
					Value::choice(test, value, other, result, span)
				} else {
					value
				});
			}
			selected
		})
	}
}
