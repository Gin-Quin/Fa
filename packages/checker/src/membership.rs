//! Membership, equality and patterns can restrict a string or float to a set of literals.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ArrayId, Expression, ExpressionKind, Integer, Type};
use crate::codes;
use crate::facts::{Condition, Origin, Side};
use crate::intervals::Interval;
use crate::scopes::Body;
use crate::syntax;
use crate::values::{Value, Wants};

/// The positions of a literal union plus one final position for any other
/// value. The normal condition and join rules decide when that last position
/// has been excluded. A new assignment changes the origin of the local.
#[derive(Clone)]
pub struct LiteralTest {
	pub source: Origin,
	members: Type,
	pub position: Side,
}

impl Body<'_> {
	pub fn literal_members(&self, current: Side) -> Option<(Type, Side)> {
		let source = current.origin?;
		self.literal_tests.iter().rev().find_map(|test| {
			if test.source != source {
				return None;
			}
			let position = self.facts.resolve(test.position);
			(position.interval.maximum < test.position.interval.maximum)
				.then_some((test.members, position))
		})
	}
}

impl<'tree> Checker<'tree> {
	pub fn membership(
		&mut self,
		body: &mut Body<'tree>,
		value: usize,
		collection: usize,
		negated: bool,
		span: SourceSpan,
	) -> Option<Value> {
		if self.tree.has_range(collection) {
			return self.pattern_expression(body, value, collection, negated, span);
		}
		if let syntax::View::Union(_) = syntax::view(self.tree, collection) {
			self.error(
				codes::NOT_A_COLLECTION,
				"These alternatives have no range: remove `in`, or test each collection separately",
				self.span(collection),
			);
			return None;
		}
		let (item, values) = if syntax::key_set(self.tree, value) {
			self.key_set_operands(body, value, collection, Wants::Value)?
		} else {
			let item = self.value(body, value, Wants::Value)?;
			if !item.effects.completes {
				return Some(item.at(span));
			}
			let wants =
				self.key_set_wants(collection, Wants::Type(item.value_type()), Wants::Value);
			let values = self.after_arguments(body, [&item.expression], |checker, body| {
				checker.value(body, collection, wants)
			})?;
			(item, values)
		};
		if !values.effects.completes {
			return Some(values.after(item).at(span));
		}
		let test = match values.value_type() {
			Type::Table(id) => {
				let key = self.typed(body, item, Wants::Type(self.types.table_key(id)), false)?;
				self.table_membership(body, values, key, true, span)
			}
			Type::Array(id) if !id.is_bytes() => {
				self.array_membership(body, item, values, id, span)
			}
			kind if self.expected_flags(Wants::Type(kind)).is_some() => {
				self.flag_membership(item, values, span)
			}
			kind if self.is_range(kind) => self.range_membership(body, item, values, span),
			other => {
				self.error(
					codes::NOT_A_COLLECTION,
					format!("Cannot test membership in {}", self.describe(other)),
					values.span(),
				);
				return None;
			}
		}?;
		Some(if negated { Self::negation(test) } else { test })
	}

	fn comparable_item(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		item: Value,
		id: ArrayId,
		span: SourceSpan,
	) -> Option<(Value, Value)> {
		let element = self.types.item_type(id);
		let item = self.adapted(item, element)?;
		if !self.comparable(item.value_type(), element) {
			self.error(
				codes::INCOMPATIBLE_COMPARISON,
				format!(
					"Cannot compare {} with the items of {}",
					self.describe(item.value_type()),
					self.describe(array.value_type())
				),
				span,
			);
			return None;
		}
		let item_type = item.value_type();
		let (array, item) = if self.types.accepts(element, item_type) {
			(array, self.record_store(body, item, element)?)
		} else if self.types.accepts(item_type, element)
			&& self.types.changes_records(element, item_type)
		{
			let target = self.types.array_with_storage(item_type, id.storage);
			(self.record_store(body, array, target)?, item)
		} else {
			(array, item)
		};
		self.check_borrowed_input(body, &array);
		self.check_borrowed_input(body, &item);
		Some((array, item))
	}

	pub fn search_array(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		id: ArrayId,
		argument: usize,
		name: &str,
		span: SourceSpan,
	) -> Option<Value> {
		// An implicit member or key set needs the element type. A computed
		// operand keeps its own type for the ordinary comparison rule.
		let expected = Wants::Type(self.types.item_type(id));
		let wants = match syntax::view(self.tree, argument) {
			syntax::View::ImplicitMember(_) => expected,
			_ => self.key_set_wants(argument, expected, Wants::Value),
		};
		let item = self.value(body, argument, wants)?;
		if !item.effects.completes {
			return Some(item.after(array).at(span));
		}
		let (array, item) = self.comparable_item(body, array, item, id, span)?;
		let effects = array.effects.then(item.effects);
		let result = if name == "includes" {
			Type::Boolean
		} else {
			self.optional(Type::Integer(self.integer()))
		};
		let kind = ExpressionKind::FindInArray {
			array: Box::new(array.expression),
			item: Box::new(item.expression),
		};
		Some(Value::new(kind, result, span).with(None, effects))
	}

	fn array_membership(
		&mut self,
		body: &mut Body<'tree>,
		item: Value,
		array: Value,
		id: ArrayId,
		span: SourceSpan,
	) -> Option<Value> {
		let (array, item) = self.comparable_item(body, array, item, id, span)?;
		let condition = match &array.expression.kind {
			ExpressionKind::Array(items) => self.literal_membership(body, &item, items),
			_ => None,
		};
		let effects = item.effects.then(array.effects);
		let kind = ExpressionKind::InArray {
			item: Box::new(item.expression),
			array: Box::new(array.expression),
		};
		let mut result = Value::new(kind, Type::Boolean, span).with(None, effects);
		result.condition = condition;
		Some(result)
	}

	fn literal_membership(
		&mut self,
		body: &mut Body,
		item: &Value,
		items: &[Expression],
	) -> Option<Condition> {
		if items.is_empty() {
			return None;
		}
		if matches!(item.value_type(), Type::Integer(_) | Type::Boolean) {
			return any(items, &|element| {
				let value = match (item.value_type(), &element.kind) {
					(Type::Integer(_), ExpressionKind::Integer(value)) => *value,
					(Type::Boolean, ExpressionKind::Boolean(value)) => {
						Integer::from(i128::from(*value))
					}
					_ => return None,
				};
				Some(Condition::equal(
					item.side(),
					Side::within(Interval::exact(value)),
				))
			});
		}
		let mut literals = Vec::new();
		for value in items {
			let literal = match &value.kind {
				ExpressionKind::String(text) => self.types.add_literal(text),
				ExpressionKind::Float(bits)
					if value.value_type == Type::Float && f64::from_bits(*bits).is_finite() =>
				{
					Type::float_literal(f64::from_bits(*bits))
				}
				ExpressionKind::None => Type::None,
				_ => return None,
			};
			if self.types.accepts(item.value_type(), literal) {
				literals.push(literal);
			}
		}
		if literals.is_empty() {
			return None;
		}
		// Finite alternatives already have positions. Using them also narrows
		// the negative branch to the remaining alternatives.
		if let Type::Union(union) = item.value_type()
			&& literals
				.iter()
				.all(|literal| self.types.alternatives(union).contains(literal))
		{
			return any(&literals, &|literal| {
				Some(item.holds(self, union, *literal))
			});
		}
		self.literal_test(body, item, literals)
	}

	/// Reserve one position for values outside the matched set. The test
	/// only excludes that position on the path where it succeeds.
	pub(crate) fn literal_test(
		&mut self,
		body: &mut Body,
		item: &Value,
		literals: Vec<Type>,
	) -> Option<Condition> {
		let base = match literals.iter().find(|ty| **ty != Type::None)? {
			Type::BooleanLiteral(_) if matches!(item.value_type(), Type::Union(_)) => Type::Boolean,
			Type::FloatLiteral(_) => Type::Float,
			Type::Literal(_) => Type::String,
			_ => return None,
		};
		if !self.types.accepts(item.value_type(), base)
			|| !literals
				.iter()
				.all(|&ty| ty == Type::None || self.types.accepts(base, ty))
		{
			return None;
		}
		let includes_none = literals.contains(&Type::None);
		let members = self.types.union(literals);
		if self.types.accepts(members, base) {
			return None;
		}
		let outside = Integer::from(self.types.members(&members).len() as i128);
		let source = item.origin?;
		let position = body.facts.new_value(Interval {
			minimum: 0.into(),
			maximum: outside,
		});
		body.literal_tests.push(LiteralTest {
			source,
			members,
			position,
		});
		let matches = Condition::at_most(position, Side::within(Interval::exact(outside)), -1);
		let Type::Union(union) = item.value_type() else {
			return Some(matches);
		};
		// Keep the original union position too, so both a saved Boolean
		// and a later read through an alias can use the proof. Only none
		// can be excluded completely on the negative path.
		let present = item.holds(self, union, base);
		let none = includes_none.then(|| item.holds(self, union, Type::None));
		let possible = match &none {
			Some(absent) => Condition::Or(Box::new(present), Box::new(absent.clone())),
			None => present,
		};
		Some(Condition::And(Box::new(possible), Box::new(matches)).covers(none.as_slice()))
	}
}

/// Keep the depth of a disjunction logarithmic in the number of items.
pub(crate) fn any<T>(items: &[T], test: &impl Fn(&T) -> Option<Condition>) -> Option<Condition> {
	match items {
		[] => None,
		[only] => test(only),
		_ => {
			let (left, right) = items.split_at(items.len() / 2);
			Some(Condition::Or(
				Box::new(any(left, test)?),
				Box::new(any(right, test)?),
			))
		}
	}
}
