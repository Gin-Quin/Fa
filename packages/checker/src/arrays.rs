//! An array local names its length in the facts (design/checker.md, section 5.24).

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ArrayId, ExpressionKind, LocalId, Type};
use crate::codes;
use crate::indices::Bounds;
use crate::intervals::Interval;
use crate::scopes::Body;
use crate::values::{Effects, Value, Wants, Way};

impl<'tree> Checker<'tree> {
	/// Each item goes into the expected item type. Without one the items join like branches.
	pub fn array_literal(
		&mut self,
		body: &mut Body<'tree>,
		items: &[usize],
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let expected = match wants.value() {
			Wants::Type(expected) => self.types.array_item(expected),
			_ => None,
		};
		let wants = expected.map_or(Wants::Value, Wants::Type);
		let mut joined = None;
		let mut values = Vec::with_capacity(items.len());
		let mut effects = Effects::NONE;
		for &item in items {
			let value = self.operand(body, item, wants)?;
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
		let kind = ExpressionKind::Array(values);
		let length = Interval::exact(items.len() as i128);
		Some(Value::new(kind, self.types.array(item), span).with(Some(length), effects))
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
		mut array: Value,
		id: ArrayId,
		index: usize,
		span: SourceSpan,
	) -> Option<Value> {
		if crate::syntax::range(self.tree, index).is_some() {
			self.later(crate::syntax::later("an array slice", 1), span);
			return None;
		}
		body.iterated_length(&mut array);
		let wants = Wants::Type(Type::Integer(self.integer()));
		let index = self.operand(body, index, wants)?;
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
		let index = self.operand(
			body,
			arguments[0],
			Wants::Type(Type::Integer(self.integer())),
		)?;
		self.read_at(
			body,
			array,
			index,
			true,
			span,
			|checker, array, position, span| {
				Value::array_read(array, None, position, checker.types.item_type(id), span)
			},
		)
	}
}

impl Value {
	fn array_read(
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
