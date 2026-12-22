//! A comparator runs in the same order on every engine. Adjacent exchanges
//! keep equivalent items in order. A failure leaves a permutation of the
//! original array, including all exchanges completed before the failure.

use fa_parser::SourceSpan;

use super::void_block;
use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, Block, ComparisonOperator, ExpressionKind, FieldPath, LocalId, Overflow,
	PathStep, Range, Statement, Type,
};
use crate::codes;
use crate::scopes::Body;
use crate::values::{Effects, Value};

impl<'tree> Checker<'tree> {
	pub fn sorted_by(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		order: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let length = array.side();
		let mut sorted = self.capture(body, array, span, true, |checker, body, local| {
			let source = checker.local_value(body, local, span)?;
			let action = checker.sort_by(body, source.clone(), (local, Vec::new()), order, span)?;
			if !action.effects.completes {
				return Some(action);
			}
			let ty = source.value_type();
			let block = Block {
				statements: vec![Statement::Expression(action.expression)],
				result: Some(Box::new(source.expression)),
			};
			Some(Value::new(ExpressionKind::Do(block), ty, span).with(None, action.effects))
		})?;
		sorted.interval = Some(length.interval);
		sorted.origin = length.origin;
		Some(sorted)
	}

	pub(super) fn sort_by(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		place: (LocalId, FieldPath),
		order: usize,
		span: SourceSpan,
	) -> Option<Value> {
		self.inferred_type(array.value_type(), array.span())?;
		let item = self
			.types
			.item_type(self.types.array_id(array.value_type())?);
		let callback = self.callback(body, order, vec![item, item], None)?;
		let effects = array.effects;
		let mut sorted = self.capture(body, callback, span, true, |checker, body, local| {
			let order = checker.local_value(body, local, span)?;
			checker.insertion_sort(body, array, place, order, item, span)
		})?;
		sorted.effects = effects.then(sorted.effects);
		Some(sorted)
	}

	fn insertion_sort(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		(local, path): (LocalId, FieldPath),
		order: Value,
		item: Type,
		span: SourceSpan,
	) -> Option<Value> {
		let Type::Function(id) = order.value_type() else {
			return None;
		};
		let signature = self.types.function(id);
		let (count, result, errors) = (
			signature.parameters.len(),
			signature.result,
			signature.errors,
		);
		if !result.is_number() && !self.types.only_integers(result) {
			self.error(
				codes::TYPE_MISMATCH,
				"An order function must return a number",
				span,
			);
			return None;
		}
		if errors != Type::Never {
			self.fails(body, errors, Some("order"), span)?;
		}
		let integer = Type::Integer(self.integer());
		let index = body.temporary(span, integer)?;
		let cursor = body.temporary(span, integer)?;
		let saved = body.temporary(span, item)?;
		let at = |local| Value::new(ExpressionKind::Local(local), integer, span);
		let zero = Value::integer(0.into(), integer, span);
		let one = Value::integer(1.into(), integer, span);
		let within = self.compared(
			vec![at(cursor), zero.clone()],
			&[ComparisonOperator::Greater],
			span,
		)?;
		// In the inner loop 0 < cursor <= index < array.length.
		let previous = Value::new(
			ExpressionKind::Arithmetic {
				operator: ArithmeticOperator::Subtract,
				left: Box::new(at(cursor).expression),
				right: Box::new(one.expression.clone()),
				overflow: Overflow::Impossible,
			},
			integer,
			span,
		);
		let read = |at| Value::array_read(array.clone(), None, at, item, span);
		let left = read(previous.clone());
		let right = read(at(cursor));
		let compared =
			order.invoke_callback(vec![left.clone(), right.clone()], count, result, span);
		let inverted = self.compared(vec![compared, zero], &[ComparisonOperator::Greater], span)?;
		let write = |at: Value, value: Value| {
			let mut path = path.clone();
			path.push(PathStep::Index(array.value_type(), Box::new(at.expression)));
			Statement::Assign {
				local,
				path,
				value: value.expression,
			}
		};
		let swap = Block {
			statements: vec![
				Statement::Declare {
					local: saved,
					value: left.expression,
				},
				write(previous.clone(), right),
				write(
					at(cursor),
					Value::new(ExpressionKind::Local(saved), item, span),
				),
				Statement::Assign {
					local: cursor,
					path: Vec::new(),
					value: previous.expression,
				},
			],
			result: None,
		};
		let step = Value::new(
			ExpressionKind::If {
				condition: Box::new(inverted.expression),
				then_block: swap,
				else_block: Some(Block {
					statements: vec![Statement::Break(None)],
					result: None,
				}),
			},
			Type::Void,
			span,
		);
		let insert = Statement::While {
			binding: None,
			condition: within.expression,
			body: Block {
				statements: vec![Statement::Expression(step.expression)],
				result: None,
			},
		};
		let visit = Statement::For {
			local: index,
			code_point: None,
			range: Box::new(Range::Direct {
				start: one.expression,
				end: Some(Box::new(self.length(array, span).expression)),
				inclusive: false,
				span,
			}),
			body: Block {
				statements: vec![
					Statement::Declare {
						local: cursor,
						value: at(index).expression,
					},
					insert,
				],
				result: None,
			},
			body_completes: true,
		};
		Some(void_block(vec![visit], Effects::NONE, span))
	}
}
