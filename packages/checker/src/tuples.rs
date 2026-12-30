//! Tuples: object types whose fields are named by their positions, `0`, `1`, …, so that only
//! their written forms are their own (design/checker.md, section 5.19).

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ExpressionKind, Field, IntegerBase, Kind, ObjectPart, Type};
use crate::codes;
use crate::constants::ConstantError;
use crate::iteration::place;
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::{Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	/// `Tuple<Integer, String>`: at least two items, each a type that has values.
	pub fn tuple_type(&mut self, items: &[usize], span: SourceSpan) -> Option<Type> {
		if items.len() < 2 {
			self.error(
				codes::TOO_FEW_ITEMS,
				"A tuple has at least two items: write the type of the value itself",
				span,
			);
			return None;
		}
		let mut fields = Some(Vec::with_capacity(items.len()));
		for (position, &item) in items.iter().enumerate() {
			let field = self
				.written_type(item, false)
				.map(|value_type| Field::new(position.to_string(), value_type));
			match (field, &mut fields) {
				(Some(field), Some(fields)) => fields.push(field),
				_ => fields = None,
			}
		}
		Some(Type::Object(self.types.add_object(fields?)))
	}

	/// `(1, "one")`: each item goes into the item of the expected tuple type, when it has as many,
	/// as an argument into its parameter. Otherwise each item has the type that a declaration
	/// without a type gives its value. The items are evaluated in the written order.
	pub fn tuple_literal(
		&mut self,
		body: &mut Body<'tree>,
		items: &'tree [usize],
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let expected = match self.wanted(wants, Kind::Tuple) {
			Wants::Type(Type::Object(tuple))
				if self.types.is_tuple(tuple) && self.types.fields(tuple).len() == items.len() =>
			{
				Some(tuple)
			}
			_ => None,
		};
		let mut given = Some(Vec::with_capacity(items.len()));
		let mut fields = Vec::with_capacity(items.len());
		let mut effects = Effects::NONE;
		for (position, &item) in items.iter().enumerate() {
			let checked = match expected {
				Some(tuple) => {
					let item_type = self.types.fields(tuple)[position].value_type;
					let value = self.value(body, item, Wants::Type(item_type));
					value.map(|value| (value, item_type))
				}
				None => self.tail(body, item, Wants::Value).and_then(|value| {
					self.named(value, None, "this item", "Tuple<Integer?, String>")
				}),
			};
			match (checked, &mut given) {
				(Some((value, value_type)), Some(given)) => {
					effects = effects.then(value.effects);
					given.push(ObjectPart::Value(position, value.expression));
					fields.push(Field::new(position.to_string(), value_type));
				}
				_ => given = None,
			}
			if !effects.completes {
				return Some(Value::stopped_object(given?, effects, span));
			}
		}
		let kind = ExpressionKind::Object(given?);
		let tuple = Type::Object(self.types.add_object(fields));
		Some(Value::new(kind, tuple, span).with(None, effects))
	}

	/// `a, b` without parentheses. Braces that hold fields, like `=> { x = 0, y = 0 }`, are a
	/// block whose statement is such a list.
	pub fn tuple_without_parentheses(
		&mut self,
		items: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let text = self.tree.source.get(span.start..span.end).unwrap_or("…");
		let holds_fields = items.iter().any(|&item| {
			matches!(
				syntax::view(self.tree, item),
				View::Assignment { operator: None, .. }
			)
		});
		let (code, message) = match holds_fields {
			true => (
				codes::BLOCK_OF_FIELDS,
				format!(
					"Braces that hold statements are a block, not an object: write the type before them, like `Point {{ {text} }}`"
				),
			),
			false => (
				codes::TUPLE_WITHOUT_PARENTHESES,
				format!("A tuple is written between parentheses: write `({text})`"),
			),
		};
		self.error(code, message, span);
		None
	}

	/// Read the collection before checking the index.
	pub fn item(
		&mut self,
		body: &mut Body<'tree>,
		target: usize,
		index: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let outside = self.reads_side.replace(self.span(target));
		let value = self.value(body, target, Wants::Operand);
		self.reads_side = outside;
		let mut value = value?;
		self.check_borrowed_input(body, &value);
		let Some(many) = value.side.take_if(|many| many.is_list()) else {
			self.no_side(&value)?;
			return self.item_of(body, value, index, span, false);
		};
		if syntax::range(self.tree, index).is_none() && body.cover.is_none() {
			let message = "`[]` can fail with `IndexError`: use `get`, `try` or `catch`";
			self.error(codes::UNHANDLED_ERROR, message, span);
			return None;
		}
		let slot = self.item_of(body, value, index, span, false)?;
		if matches!(slot.value_type(), Type::Array(_)) {
			let message = "A range does not select the elements of a side: use `filter`, which receives their index too";
			self.error(codes::TYPE_MISMATCH, message, span);
			return None;
		}
		let item = self.types.collection_item(many.items.value_type())?;
		Some(many.items.clone().indexed(None, slot, item, span))
	}

	/// A tuple position, an array item or a UTF-16 code unit.
	pub fn item_of(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		index: usize,
		span: SourceSpan,
		writing: bool,
	) -> Option<Value> {
		if !value.effects.completes {
			return Some(value.at(span));
		}
		let value = self.present(value, "[…]")?;
		let container = value.expression.clone();
		body.selecting(|body, mark| {
			let item = self.selected_item(body, value, index, span, writing)?;
			let given = self.types.given(&container);
			let mut path = Vec::new();
			if let Some(local) = place(given, Some(&mut path)) {
				self.check_reference(body, local, container.span)?;
				// The length of a place is read again once the index has changed it.
				let measured = std::ptr::eq(given, &container);
				if body.invalidated(&self.types, mark, local, &path, !measured) {
					self.changing_index(self.span(index));
					return None;
				}
			}
			Some(item)
		})
	}

	pub(crate) fn changing_index(&mut self, span: SourceSpan) {
		self.error(
			codes::CONFLICTING_CHANGE,
			"This index changes the place that it selects from. Compute it first with `let`",
			span,
		);
	}

	fn selected_item(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		index: usize,
		span: SourceSpan,
		writing: bool,
	) -> Option<Value> {
		let id = match value.value_type() {
			Type::Function(_) if !writing => {
				let slice = self.reflecting(Some(body), &[index], |checker| {
					checker.composition_slice(value, index, span)
				});
				return Some(slice?.0);
			}
			Type::Table(id) if id.is_map() => return self.map_item(body, value, id, index, span),
			ty @ Type::Array(_) if ty.is_pool() => {
				self.error(
					codes::TYPE_MISMATCH,
					"The elements of a pool have no positions. Keep the reference that `add` gives, or look for one with `find`",
					span,
				);
				return None;
			}
			Type::Array(_) | Type::String => {
				return self.sequence_item(body, value, index, span, writing);
			}
			Type::Object(id) if self.types.is_tuple(id) => id,
			Type::Object(_) if let Some(key) = self.constant_key_of(body, index) => {
				return self.field_named(body, value, &key?, index, span);
			}
			_ => {
				let owner = self.describe(value.value_type());
				self.error(
					codes::TYPE_MISMATCH,
					format!("Cannot index {owner}. Use a tuple, array, string or byte sequence"),
					span,
				);
				return None;
			}
		};
		let count = self.types.fields(id).len();
		let index_span = self.span(index);
		let position = self.reflecting(Some(body), &[index], |checker| {
			checker.constant_integer(index, IntegerBase::Integer)
		});
		let (code, problem) = match position {
			Ok(number) => match usize::try_from(number) {
				Ok(position) if position < count => {
					return self.observed_field(body, self.field_at(value, id, position, span));
				}
				_ => (
					codes::INDEX_OUTSIDE,
					format!("This tuple has {count} items"),
				),
			},
			Err(ConstantError::Reported) => return None,
			Err(_) if matches!(syntax::view(self.tree, index), View::Invalid) => return None,
			Err(ConstantError::Invalid) => (
				codes::COMPUTED_INDEX,
				"A tuple index must be a constant integer so the type of its item is known"
					.to_string(),
			),
		};
		let last = count - 1;
		self.error(
			code,
			format!("{problem}: write `[0]` to `[{last}]`"),
			index_span,
		);
		None
	}
}
