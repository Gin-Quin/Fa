//! An array local names its length in the facts (design/checker.md, section 5.24).

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ArrayId, ExpressionKind, Kind, Type};
use crate::codes;
use crate::facts::{Bound, Proof, Side};
use crate::intervals::Interval;
use crate::scopes::Body;
use crate::syntax::{self, View, later};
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
		let expected = match self.wanted(wants, Kind::Tuple) {
			Wants::Type(Type::Array(id)) => Some(self.types.item_type(id)),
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
		let Some(item) = expected.or_else(|| joined?.value_type) else {
			self.error(
				codes::EMPTY_ARRAY,
				"An empty array needs a type: write `let items: Array<Integer> = []`",
				span,
			);
			return None;
		};
		let kind = ExpressionKind::Array(values);
		let length = Interval::exact(items.len() as i128);
		Some(Value::new(kind, self.types.array(item), span).with(Some(length), effects))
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
		index: usize,
		span: SourceSpan,
	) -> Option<Value> {
		if matches!(syntax::view(self.tree, index), View::Integer(literal) if literal.is_negative) {
			self.later(later("a negative array index", 1), self.span(index));
			return None;
		}
		let index = self.operand(body, index, Wants::Type(Type::Integer(self.integer())))?;
		self.prove_index(body, &array, &index)?;
		let effects = array.effects.then(index.effects);
		let kind = ExpressionKind::Index {
			array: Box::new(array.expression),
			index: Box::new(index.expression),
		};
		Some(Value::new(kind, self.types.item_type(id), span).with(None, effects))
	}

	fn prove_index(&mut self, body: &Body, array: &Value, index: &Value) -> Option<()> {
		let lower = body.facts.prove(Bound {
			left: Side::within(Interval::exact(0)),
			right: index.side(),
			maximum: 0,
		});
		let upper = body.facts.prove(Bound {
			left: index.side(),
			right: array.side(),
			maximum: -1,
		});
		match (lower, upper) {
			(Proof::Always, Proof::Always) => return Some(()),
			(Proof::Never, _) | (_, Proof::Never) => {
				let mut message = "The index is out of bounds".to_string();
				if let Some(length) = array.constant() {
					message.push_str(&format!(
						": {} has {length} items",
						self.subject(array.span())
					));
				}
				self.error(codes::ARRAY_INDEX_OUTSIDE, message, index.span());
			}
			_ => {
				let guard = match (lower, upper) {
					(Proof::Always, _) => "index < items.length",
					(_, Proof::Always) => "index >= 0",
					_ => "index >= 0 and index < items.length",
				};
				self.error(
					codes::LATER_LEVEL,
					format!(
						"An unproven index can throw `IndexError`: test it first, like `if {guard}`"
					),
					index.span(),
				);
			}
		}
		None
	}
}
