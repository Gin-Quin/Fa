//! An array local names its length in the facts (design/checker.md, section 5.24).

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ArithmeticOperator, ArrayId, ExpressionKind, Integer, LocalId, Type};
use crate::codes;
use crate::indices::Bounds;
use crate::intervals::{self, Interval};
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::{Effects, Value, Wants, Way};

impl<'tree> Checker<'tree> {
	pub fn inline_array(&mut self, arguments: &[usize], span: SourceSpan) -> Option<Type> {
		let [item, bound] = arguments else {
			self.error(
				codes::INLINE_CAPACITY,
				"Write an item type and a capacity, as in `InlineArray<Integer, 4>`",
				span,
			);
			return None;
		};
		let item = self.written_type(*item, false)?;
		let Some(capacity) = self
			.constant_integer(*bound)
			.and_then(|value| u32::try_from(value).ok())
		else {
			self.error(
				codes::INLINE_CAPACITY,
				"An inline capacity must be a constant integer from 0 to 4294967295",
				self.span(*bound),
			);
			return None;
		};
		Some(self.types.array_with_capacity(item, Some(capacity)))
	}

	/// Closed integer expressions use the same arithmetic and target bounds
	/// as ordinary expressions. No call or local is evaluated while forming a type.
	fn constant_integer(&mut self, index: usize) -> Option<Integer> {
		self.nested(self.span(index), 1, |checker| {
			let range = Interval::of(checker.integer());
			let value = match syntax::view(checker.tree, index) {
				View::Integer(literal) => crate::expressions::signed(literal),
				View::Negate(inner) => -checker.constant_integer(inner)?,
				View::Arithmetic { operator, operands } => {
					use ArithmeticOperator::*;
					let (first, rest) = operands.split_first()?;
					let mut result = Interval::exact(checker.constant_integer(*first)?);
					for &operand in rest {
						let right = checker.constant_integer(operand)?;
						match operator {
							Divide => return None,
							FloorDivide | FloorRemainder if right == 0 => return None,
							Power if right < 0 => return None,
							_ => {}
						}
						result = intervals::arithmetic(operator, result, Interval::exact(right));
						if !range.contains(result) || result.minimum != result.maximum {
							return None;
						}
					}
					result.minimum
				}
				_ => return None,
			};
			range.contains(Interval::exact(value)).then_some(value)
		})
	}

	/// Each item goes into the expected item type. Without one the items join like branches.
	pub fn array_literal(
		&mut self,
		body: &mut Body<'tree>,
		items: &[usize],
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let target = match wants.value() {
			Wants::Type(expected) | Wants::ArraySource(expected) => self.types.array_id(expected),
			_ => None,
		};
		let capacity = target.and_then(|id| id.capacity);
		if let Some(limit) = capacity
			&& items.len() > limit as usize
		{
			self.error(
				codes::INLINE_FULL,
				format!(
					"This literal has {} items but its inline array holds at most {limit}",
					items.len()
				),
				span,
			);
			return None;
		}
		let expected = target.map(|id| self.types.item_type(id));
		let wants = expected.map_or(Wants::Value, Wants::Type);
		let mut joined = None;
		let mut values = Vec::with_capacity(items.len());
		let mut effects = Effects::NONE;
		for &item in items {
			let value = self.value(body, item, wants)?;
			if !value.effects.completes {
				values.push(value.expression);
				return Some(Value::stopped_operands(
					values,
					effects.then(value.effects),
					span,
				));
			}
			if value.value_type() == Type::Void {
				self.error(
					codes::VOID_VALUE,
					"This expression gives no value for the array item",
					value.span(),
				);
				return None;
			}
			if expected.is_none() {
				let way = Way::of_value(&value);
				joined = Some(match joined {
					None => way,
					Some(previous) => self.join(previous, way, wants)?,
				});
			}
			effects = effects.then(value.effects);
			values.push(value.expression);
		}
		let item = expected
			.or_else(|| joined?.value_type)
			.unwrap_or(Type::Never);
		if expected.is_none() {
			values = values
				.into_iter()
				.map(|value| self.joined_record(body, value, item))
				.collect::<Option<_>>()?;
		}
		let kind = ExpressionKind::Array(values);
		let length = Interval::exact(items.len() as i128);
		Some(
			Value::new(kind, self.types.array_with_capacity(item, capacity), span)
				.with(Some(length), effects),
		)
	}

	/// A declaration must give every array a known item type after joining its ways.
	pub fn inferred_type(&mut self, value_type: Type, span: SourceSpan) -> Option<Type> {
		if self.types.needs_item_type(value_type) {
			self.error(
				codes::EMPTY_ARRAY,
				"An empty array needs a type: write `let items: Array<Integer> = []`",
				span,
			);
			return None;
		}
		Some(value_type)
	}

	pub fn length(&self, array: Value, span: SourceSpan) -> Value {
		let side = array.side();
		let kind = ExpressionKind::Length(Box::new(array.expression));
		let mut value = Value::new(kind, Type::Integer(self.integer()), span)
			.with(Some(side.interval), array.effects);
		value.origin = side.origin;
		value
	}

	pub fn array_item(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		id: ArrayId,
		index: Value,
		span: SourceSpan,
	) -> Option<Value> {
		let bounds = Bounds::new(body, array.side(), index.side(), false);
		let local = if bounds.needs_length(&index) {
			Some(body.temporary(span, Type::Integer(self.integer()))?)
		} else {
			None
		};
		let mut length = self.length(array.clone(), array.span());
		if let Some(local) = local {
			length.expression.kind = ExpressionKind::Local(local);
			length.effects = Effects::NONE;
		}
		let position = self.checked_position(body, length, index, bounds, "[]")?;
		Some(Value::array_read(
			array,
			local,
			position,
			self.types.item_type(id),
			span,
		))
	}

	pub fn array_get(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		id: ArrayId,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		self.argument_count("get", span, arguments, ["index"].into_iter())?;
		let index = self.value(
			body,
			arguments[0],
			Wants::Type(Type::Integer(self.integer())),
		)?;
		self.read_at(
			body,
			array,
			index,
			None,
			span,
			|checker, array, position, span| {
				Value::array_read(array, None, position, checker.types.item_type(id), span)
			},
		)
	}
}

impl Value {
	pub fn array_read(
		array: Value,
		length: Option<LocalId>,
		index: Value,
		item: Type,
		span: SourceSpan,
	) -> Self {
		let effects = array.effects.then(index.effects);
		let kind = ExpressionKind::Index {
			array: Box::new(array.expression),
			length,
			index: Box::new(index.expression),
		};
		Value::new(kind, item, span).with(None, effects)
	}
}
