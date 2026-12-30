//! An index counts from the beginning when nonnegative and from the end otherwise.
//! Check the original index, so even a failure reports the value the program supplied.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, ComparisonOperator, ExpressionKind, Integer, LengthUse, Overflow, Type,
};
use crate::codes;
use crate::facts::{Bound, Proof, Side};
use crate::intervals::Interval;
use crate::scopes::Body;
use crate::values::Value;

/// The original index must be in `-length..length`. Insertion and an exclusive
/// endpoint allow one more position, just beyond the last item.
#[derive(Clone, Copy)]
pub struct Bounds {
	lower: Proof,
	upper: Proof,
	end_allowed: bool,
}

impl Bounds {
	/// A field of a stored Range can be absent, even when every present
	/// value would fail the check. Test it only on the present branch.
	pub fn stored(end_allowed: bool) -> Self {
		Self {
			lower: Proof::Unknown,
			upper: Proof::Unknown,
			end_allowed,
		}
	}

	pub fn new(body: &Body, length: Side, index: Side, end_allowed: bool) -> Self {
		let lower = body.facts.prove(Bound {
			left: Side::within(Interval {
				minimum: -length.interval.maximum,
				maximum: -length.interval.minimum,
			}),
			right: index,
			maximum: Integer::ZERO,
		});
		let mut upper = body.facts.prove(Bound {
			left: index,
			right: length,
			maximum: if end_allowed {
				Integer::ZERO
			} else {
				-Integer::ONE
			},
		});
		if !end_allowed && length.interval.maximum == 0 {
			upper = Proof::Never;
		}
		Self {
			lower,
			upper,
			end_allowed,
		}
	}

	pub fn proof(self) -> Proof {
		match (self.lower, self.upper) {
			(Proof::Always, Proof::Always) => Proof::Always,
			(Proof::Never, _) | (_, Proof::Never) => Proof::Never,
			_ => Proof::Unknown,
		}
	}

	pub fn needs_length(self, index: &Value) -> bool {
		self.proof() != Proof::Always || index.side().interval.minimum < 0
	}

	/// Only the bounds that facts have not settled are compared at run time.
	pub fn test(self, checker: &mut Checker, index: Value, length: Value) -> Option<Value> {
		let span = index.span();
		if self.proof() != Proof::Unknown {
			return Some(Value::boolean(self.proof() == Proof::Always, span));
		}
		let mut values = Vec::new();
		let mut operators = Vec::new();
		if self.lower == Proof::Unknown {
			let kind = ExpressionKind::Negate {
				operand: Box::new(length.expression.clone()),
				overflow: Overflow::Impossible,
			};
			values.push(Value::new(kind, length.value_type(), span));
			operators.push(ComparisonOperator::LessOrEqual);
		}
		values.push(index);
		if self.upper == Proof::Unknown {
			values.push(length);
			operators.push(if self.end_allowed {
				ComparisonOperator::LessOrEqual
			} else {
				ComparisonOperator::Less
			});
		}
		checker.compared(values, &operators, span)
	}
}

impl<'tree> Checker<'tree> {
	/// Only negative offsets take the addition path. A sum of integers of opposite signs fits.
	pub fn normalized(&mut self, length: Value, index: Value) -> Option<Value> {
		let bounds = index.side().interval;
		if bounds.minimum >= 0 {
			return Some(index);
		}
		let span = index.span();
		let integer = Type::Integer(self.integer());
		let interval = length.side().interval;
		let sum = Interval {
			minimum: interval.minimum + bounds.minimum,
			maximum: interval.maximum + bounds.maximum,
		};
		let kind = ExpressionKind::Arithmetic {
			operator: ArithmeticOperator::Add,
			left: Box::new(length.expression),
			right: Box::new(index.expression.clone()),
			overflow: Overflow::Impossible,
		};
		let from_end = Value::new(kind, integer, span).with(Some(sum), index.effects);
		if bounds.maximum < 0 {
			return Some(from_end);
		}
		let zero = Value::integer(Integer::ZERO, integer, span);
		let negative =
			self.compared(vec![index.clone(), zero], &[ComparisonOperator::Less], span)?;
		Some(Value::choice(negative, from_end, index, integer, span))
	}

	pub fn checked_position(
		&mut self,
		body: &mut Body<'tree>,
		length: Value,
		index: Value,
		bounds: Bounds,
		operation: &str,
	) -> Option<Value> {
		let span = index.span();
		match bounds.proof() {
			// The next rounds of a loop can find another length.
			Proof::Never if self.loops.is_rehearsal() => return self.normalized(length, index),
			Proof::Never => {
				let message = match length.constant() {
					Some(n) => format!("The index is out of bounds for a length of {n}"),
					None => "The index is out of bounds".to_owned(),
				};
				self.error(codes::ARRAY_INDEX_OUTSIDE, message, span);
				return None;
			}
			Proof::Always
				if index.side().interval.minimum >= 0 || index.side().interval.maximum < 0 =>
			{
				return self.normalized(length, index);
			}
			_ => {}
		}
		if body.cover.is_none() && bounds.proof() == Proof::Unknown {
			let name = self
				.tree
				.source
				.get(span.start..span.end)
				.filter(|text| !text.contains('\n'))
				.unwrap_or("index");
			let source = length.span();
			let items = self
				.tree
				.source
				.get(source.start..source.end)
				.filter(|text| !text.contains('\n'))
				.unwrap_or("items");
			// The length of an item or of a computed list has no storage of its own, so a
			// test of it proves nothing at the next read. A name gives it one.
			let unnamed = length.origin.is_none();
			let (naming, items) = if unnamed {
				(
					format!("Give `{items}` a name, like `items`, then test"),
					"items",
				)
			} else {
				("Test".to_owned(), items)
			};
			let upper = if bounds.end_allowed { "<=" } else { "<" };
			let guard = match (bounds.lower, bounds.upper) {
				(Proof::Always, _) => format!("{name} {upper} {items}.length"),
				(_, Proof::Always) => format!("-{items}.length <= {name}"),
				_ => format!("-{items}.length <= {name} {upper} {items}.length"),
			};
			let others = match operation {
				"[]" => "`get`, `try` or `catch`",
				_ => "`try` or `catch`",
			};
			self.error(codes::UNHANDLED_ERROR,
				format!("`{operation}` can fail with `IndexError`. {naming} the index with `if {guard}`, or use {others}."), span);
			return None;
		}
		self.held(body, index, span, |checker, body, local| {
			let index = checker.local_value(body, local, span)?;
			let position = checker.normalized(length.clone(), index.clone())?;
			if bounds.proof() == Proof::Always {
				return Some(position);
			}
			let valid = bounds.test(checker, index.clone(), length.clone())?;
			let failure = checker.operation_failure(
				body,
				operation,
				"IndexError",
				vec![index, length],
				span,
			)?;
			Some(Value::choice(
				valid,
				position,
				failure,
				Type::Integer(checker.integer()),
				span,
			))
		})
	}

	/// `get` and the string operations give values. Keep the receiver even when
	/// evaluating the index reassigns it, and do not read an item on a miss.
	/// A named operation throws on a miss. An optional read returns none.
	pub fn read_at(
		&mut self,
		body: &mut Body<'tree>,
		mut sequence: Value,
		index: Value,
		operation: Option<&str>,
		span: SourceSpan,
		read: impl FnOnce(&Self, Value, Value, SourceSpan) -> Value,
	) -> Option<Value> {
		if !index.effects.completes {
			return Some(index.after(sequence).at(span));
		}
		self.measure(body, &mut sequence);
		let bounds = Bounds::new(body, sequence.side(), index.side(), false);
		if operation.is_some() && !bounds.needs_length(&index) {
			return Some(read(self, sequence, index, span));
		}
		let source_span = sequence.span();
		self.held_operand(
			body,
			sequence,
			span,
			index.effects.has_effect,
			|checker, body, local| {
				let sequence = checker.local_value(body, local, source_span)?;
				let length = checker.length_for(LengthUse::Bound, sequence.clone(), source_span);
				if let Some(operation) = operation {
					let position =
						checker.checked_position(body, length, index, bounds, operation)?;
					return Some(read(checker, sequence, position, span));
				}
				let index_span = index.span();
				checker.held(body, index, span, |checker, body, local| {
					let index = checker.local_value(body, local, index_span)?;
					let valid = bounds.test(checker, index.clone(), length.clone())?;
					let position = checker.normalized(length, index)?;
					let item = read(checker, sequence, position, span);
					let result = checker.optional(item.value_type());
					let missing = Value::new(ExpressionKind::None, Type::None, span);
					let effects = item.effects;
					let mut value = match bounds.proof() {
						Proof::Always => Value::new(
							ExpressionKind::Sequence(item.into_block().block),
							result,
							span,
						),
						Proof::Never => Value::new(ExpressionKind::None, result, span),
						Proof::Unknown => Value::choice(valid, item, missing, result, span),
					};
					value.effects = effects;
					Some(value)
				})
			},
		)
	}
}
