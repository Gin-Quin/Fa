//! A slice has the same half-open bounds for arrays and strings. Preserve
//! the source, then both written endpoints, before checking either endpoint.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, ComparisonOperator, ExpressionKind, Integer, Overflow, Statement,
	StringRead, Type,
};
use crate::codes;
use crate::indices::Bounds;
use crate::intervals::Interval;
use crate::ranges::RangeBounds;
use crate::scopes::Body;
use crate::statements::initialize;
use crate::syntax;
use crate::values::{Effects, Value, Wants};

impl Value {
	/// The checked slice already contains the ordered, normalized bounds.
	/// For a borrow keep the original place instead of copying its value.
	pub(super) fn borrow_view(&mut self) {
		let mut inner = &self.expression;
		while let ExpressionKind::Sequence(block) = &inner.kind {
			let Some(result) = &block.result else {
				return;
			};
			inner = result;
		}
		let source = match &inner.kind {
			ExpressionKind::Slice(args) => &args[0],
			ExpressionKind::ReadString {
				text,
				operation: StringRead::Unit,
				..
			} => text,
			_ => return,
		};
		let (source, saved) = if let ExpressionKind::Local(owner) = source.kind
			&& let ExpressionKind::Sequence(block) = &self.expression.kind
			&& let Some(Statement::Declare { local, value }) = block.statements.first()
			&& *local == owner
		{
			(value.clone(), Some(owner))
		} else {
			(source.clone(), None)
		};
		let mut index = self.expression.clone();
		if let Some(_) = saved
			&& let ExpressionKind::Sequence(ref mut block) = index.kind
		{
			block.statements.remove(0);
		}
		self.expression.kind = ExpressionKind::Index {
			array: Box::new(source),
			index: crate::checked::Index::plain(index),
			input: Some(crate::checked::IndexInput::View(saved)),
		};
	}
}

enum Selection {
	Written(Box<RangeBounds>, bool),
	Stored(Box<Value>),
}

impl Selection {
	fn effects(&self) -> Effects {
		match self {
			Self::Written(bounds, _) => [bounds.start.as_ref(), bounds.end.as_ref()]
				.into_iter()
				.flatten()
				.fold(Effects::NONE, |all, bound| all.then(bound.effects)),
			Self::Stored(range) => range.effects,
		}
	}
}

impl<'tree> Checker<'tree> {
	pub fn sequence_item(
		&mut self,
		body: &mut Body<'tree>,
		mut sequence: Value,
		index: usize,
		span: SourceSpan,
		writing: bool,
	) -> Option<Value> {
		if matches!(sequence.value_type(), Type::Array(_)) {
			body.iterated_length(&mut sequence);
		}
		let selection = if let Some(range) = syntax::range(self.tree, index) {
			Selection::Written(Box::new(self.range_bounds(body, &range)?), range.inclusive)
		} else {
			let mark = body.written();
			let value = self.value(body, index, Wants::Operand)?;
			if !value.effects.completes {
				return Some(value.after(sequence).at(span));
			}
			let changed = writing && self.measure_again(body, mark, &mut sequence);
			if !self.is_range(value.value_type()) {
				let wants = Wants::Type(Type::Integer(self.integer()));
				let index = self.typed(body, value, wants, false)?;
				return match sequence.value_type() {
					Type::Array(id) if changed => {
						self.changed_array_item(body, sequence, id, index, span)
					}
					Type::Array(id) => self.array_item(body, sequence, id, index, span),
					Type::String => self.read_at(
						body,
						sequence,
						index,
						Some("[]"),
						span,
						|checker, text, index, span| {
							checker.read_string(text, index, StringRead::Unit, span)
						},
					),
					_ => unreachable!("an array or string"),
				};
			}
			Selection::Stored(Box::new(value))
		};
		let effects = selection.effects();
		if !effects.completes
			&& let Selection::Written(bounds, _) = selection
		{
			let effects = sequence.effects.then(effects);
			let prefix = [Some(sequence), bounds.start, bounds.end]
				.into_iter()
				.flatten();

			return Some(Value::stopped_operands(
				prefix.map(|v| v.expression),
				effects,
				span,
			));
		}
		if writing {
			self.error(
				codes::NOT_MUTABLE,
				"A slice gives a copy: assign the source or its items instead",
				span,
			);
			return None;
		}
		let source = sequence.span();
		let force = effects.has_effect;
		self.capture(body, sequence, span, force, |checker, body, local| {
			let held = checker.local_value(body, local, source)?;
			let held = checker.present(held, "[…]")?;
			let length = checker.length(held.clone(), source);
			let mut saved = Saved::new();
			let (start, end) = match selection {
				Selection::Written(bounds, inclusive) => {
					checker.written_slice(body, &mut saved, &length, *bounds, inclusive)?
				}
				Selection::Stored(range) => {
					checker.stored_slice(body, &mut saved, &length, *range)?
				}
			};
			checker.ordered_slice(body, saved, held, start, end, span)
		})
	}

	fn written_slice(
		&mut self,
		body: &mut Body<'tree>,
		saved: &mut Saved,
		length: &Value,
		bounds: RangeBounds,
		inclusive: bool,
	) -> Option<(Value, Value)> {
		let integer = Type::Integer(self.integer());
		let start = bounds
			.start
			.unwrap_or_else(|| Value::integer(0.into(), integer, length.span()));
		let force = bounds
			.end
			.as_ref()
			.is_some_and(|end| end.effects.has_effect);
		let start = saved.once(self, body, start, force)?;
		let end = match bounds.end {
			Some(end) => Some(saved.once(self, body, end, false)?),
			None => None,
		};
		let left = Bounds::new(body, length.side(), start.side(), true);
		let start = self.checked_position(body, length.clone(), start, left, "slice")?;
		let Some(end) = end else {
			return Some((start, length.clone()));
		};
		let right = Bounds::new(body, length.side(), end.side(), !inclusive);
		let end = self.checked_position(body, length.clone(), end, right, "slice")?;
		Some((start, if inclusive { after(end, integer) } else { end }))
	}

	/// An omitted end always means length, even if a field update left
	/// includesEnd true. An inclusive end must name an existing item.
	fn stored_slice(
		&mut self,
		body: &mut Body<'tree>,
		saved: &mut Saved,
		length: &Value,
		range: Value,
	) -> Option<(Value, Value)> {
		let span = range.span();
		if body.cover.is_none() {
			self.error(
				codes::UNHANDLED_ERROR,
				"A slice with a stored range can fail with `IndexError`: use `try` or `catch`",
				span,
			);
			return None;
		}
		let integer = Type::Integer(self.integer());
		let Type::Object(id) = range.value_type() else {
			unreachable!("a stored range")
		};
		let range = saved.once(self, body, range, false)?;
		let lower = self.field_at(range.clone(), id, 0, span);
		let upper = self.field_at(range.clone(), id, 1, span);
		let inclusive = self.field_at(range, id, 2, span);
		let start = fallback(lower, Value::integer(0.into(), integer, span));
		let start =
			self.checked_position(body, length.clone(), start, Bounds::stored(true), "slice")?;
		let none = Value::new(ExpressionKind::None, Type::None, span);
		let present = self.compared(
			vec![upper.clone(), none],
			&[ComparisonOperator::NotEqual],
			span,
		)?;
		let end = saved.once(self, body, fallback(upper, length.clone()), false)?;
		let exclusive = self.checked_position(
			body,
			length.clone(),
			end.clone(),
			Bounds::stored(true),
			"slice",
		)?;
		let last =
			self.checked_position(body, length.clone(), end, Bounds::stored(false), "slice")?;
		let bound = Value::choice(inclusive, after(last, integer), exclusive, integer, span);
		Some((
			start,
			Value::choice(present, bound, length.clone(), integer, span),
		))
	}

	/// Reversed bounds give an empty slice only after both checks succeeded.
	fn ordered_slice(
		&mut self,
		body: &mut Body<'tree>,
		mut saved: Saved,
		sequence: Value,
		start: Value,
		end: Value,
		span: SourceSpan,
	) -> Option<Value> {
		let start = saved.once(self, body, start, false)?;
		let end = saved.once(self, body, end, false)?;
		let left = start.side().interval;
		let right = end.side().interval;
		let limit = sequence.side().interval.maximum;
		let length = Interval {
			minimum: (right.minimum - left.maximum).max(Integer::ZERO).min(limit),
			maximum: (right.maximum - left.minimum).max(Integer::ZERO).min(limit),
		};
		let end = if left.maximum <= right.minimum {
			end
		} else if left.minimum >= right.maximum {
			start.clone()
		} else {
			let ordered = self.compared(
				vec![start.clone(), end.clone()],
				&[ComparisonOperator::LessOrEqual],
				span,
			)?;
			Value::choice(
				ordered,
				end,
				start.clone(),
				Type::Integer(self.integer()),
				span,
			)
		};
		let value_type = sequence.value_type();
		let kind = ExpressionKind::Slice(Box::new([
			sequence.expression,
			start.expression,
			end.expression,
		]));
		let result = Value::new(kind, value_type, span).with(Some(length), saved.effects);
		if saved.prefix.is_empty() {
			return Some(result);
		}
		let mut block = result.into_block();
		block.block.statements = saved.prefix;
		Some(block.into_value(span))
	}
}

/// Convert an inclusive end to the first excluded position. The original
/// end is within the sequence, whose length fits Integer.
fn after(end: Value, integer: Type) -> Value {
	let span = end.span();
	let interval = end.interval.map(|interval| interval.plus(1));
	let kind = ExpressionKind::Arithmetic {
		operator: ArithmeticOperator::Add,
		left: Box::new(end.expression),
		right: Box::new(Value::integer(1.into(), integer, span).expression),
		overflow: Overflow::Impossible,
	};
	Value::new(kind, integer, span).with(interval, end.effects)
}

fn fallback(field: Value, default: Value) -> Value {
	let span = field.span();
	let integer = default.value_type();
	let kind = ExpressionKind::Fallback {
		left: Box::new(field.expression),
		right: Box::new(default.expression),
	};
	Value::new(kind, integer, span)
}

struct Saved {
	prefix: Vec<Statement>,
	effects: Effects,
}

impl Saved {
	fn new() -> Self {
		Self {
			prefix: Vec::new(),
			effects: Effects::NONE,
		}
	}

	/// A local can be read in place unless a later operand could change it.
	fn once<'tree>(
		&mut self,
		checker: &mut Checker<'tree>,
		body: &mut Body<'tree>,
		value: Value,
		force: bool,
	) -> Option<Value> {
		if matches!(value.expression.kind, ExpressionKind::Integer(_))
			|| !force && matches!(value.expression.kind, ExpressionKind::Local(_))
		{
			return Some(value);
		}
		let span = value.span();
		let local = body.temporary(span, value.value_type())?;
		self.effects = self.effects.then(value.effects);
		self.prefix
			.push(initialize(checker, body, local, value, None).0);
		checker.local_value(body, local, span)
	}
}
