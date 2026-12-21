//! An array local names its length in the facts (design/checker.md, section 5.24).

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ArithmeticOperator, ArrayId, ExpressionKind, Type};
use crate::codes;
use crate::facts::{Bound, Proof, Side};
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
		if index.side().interval.maximum >= 0 {
			return self.indexed(body, array, id, index, span);
		}
		let from_end = |checker: &mut Self, body: &mut Body<'tree>, array: Value| {
			let index = checker.index_from_end(body, &array, index)?;
			checker.indexed(body, array, id, index, span)
		};
		// Keep the original read even if the index expression replaced the local.
		if matches!(array.expression.kind, ExpressionKind::Local(_)) {
			return from_end(self, body, array);
		}
		let array_span = array.span();
		self.held(body, array, span, |checker, body, local| {
			let held = checker.local_value(body, local, array_span)?;
			from_end(checker, body, held)
		})
	}

	fn index_from_end(
		&mut self,
		body: &mut Body<'tree>,
		array: &Value,
		index: Value,
	) -> Option<Value> {
		let maximum = index.side().interval.maximum;
		let span = index.span();
		let length = self.length(array.clone(), array.span());
		let mut sum = self.binary(body, ArithmeticOperator::Add, length, index, Wants::Operand)?;
		// A varying offset has no exact origin. Its greatest value still bounds
		// the difference between the sum and the length.
		if sum.origin.is_none() {
			let side = body.facts.new_value(sum.side().interval);
			body.facts.learn(Bound {
				left: side,
				right: array.side(),
				maximum,
			});
			sum.origin = side.origin;
		}
		Some(sum.at(span))
	}

	fn indexed(
		&mut self,
		body: &Body,
		array: Value,
		id: ArrayId,
		index: Value,
		span: SourceSpan,
	) -> Option<Value> {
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
			maximum: 0.into(),
		});
		let upper = body.facts.prove(Bound {
			left: index.side(),
			right: array.side(),
			maximum: (-1).into(),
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
