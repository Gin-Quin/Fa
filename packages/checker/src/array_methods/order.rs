//! A comparator runs in the same order on every engine. Adjacent exchanges
//! keep equivalent items in order. A failure leaves a permutation of the
//! original array, including all exchanges completed before the failure.

use fa_parser::SourceSpan;

use super::void_block;
use crate::callbacks::CallbackUse;
use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, Block, Builtin, Callee, ComparisonOperator, ExpressionKind, LengthUse,
	Overflow, Range, Statement, Type,
};
use crate::codes;
use crate::scopes::Body;
use crate::values::{Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	/// The receiver is copied once the argument has run.
	pub fn sorted_by(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		order: usize,
		span: SourceSpan,
	) -> Option<Value> {
		self.held_operand(body, array, span, true, |checker, body, source| {
			let array = checker.local_value(body, source, span)?;
			let (order, item) = checker.order_function(body, &array, order)?;
			checker.capture(body, order, span, true, |checker, body, order| {
				let array = checker.local_value(body, source, span)?;
				let length = array.side();
				let mut array = array.stored_collection(&checker.types);
				array.expression.value_type = checker.types.ordered_array(array.value_type());
				let mut sorted =
					checker.capture(body, array, span, true, |checker, body, copy| {
						let order = checker.local_value(body, order, span)?;
						let copy = checker.local_value(body, copy, span)?;
						let sort = checker.insertion_sort(body, copy.clone(), order, item, span)?;
						let ty = copy.value_type();
						let block = Block {
							statements: vec![Statement::Expression(sort.expression)],
							result: Some(Box::new(copy.expression)),
						};
						let kind = ExpressionKind::Sequence(block);
						Some(Value::new(kind, ty, span).with(None, sort.effects))
					})?;
				sorted.interval = Some(length.interval);
				sorted.origin = length.origin;
				Some(sorted)
			})
		})
	}

	pub(super) fn sort_by(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		order: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let (order, item) = self.order_function(body, &array, order)?;
		self.exclusive_receiver(body, &array, &order)?;
		let effects = array.effects;
		let mut sorted = self.capture(body, order, span, true, |checker, body, local| {
			let order = checker.local_value(body, local, span)?;
			checker.insertion_sort(body, array, order, item, span)
		})?;
		sorted.effects = effects.then(sorted.effects);
		Some(sorted)
	}

	fn order_function(
		&mut self,
		body: &mut Body<'tree>,
		array: &Value,
		order: usize,
	) -> Option<(Value, Type)> {
		self.inferred_type(array.value_type(), array.span())?;
		let item = self
			.types
			.item_type(self.types.array_id(array.value_type())?);
		let usage = CallbackUse {
			inferred: Wants::Number,
			..CallbackUse::borrowing(vec![item, item], None)
		};
		let order = self.callback(body, Some(array), order, usage)?;
		Some((order, item))
	}

	fn insertion_sort(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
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
		let compared = order.invoke_callback(vec![left, right], count, result, span);
		let inverted = self.compared(vec![compared, zero], &[ComparisonOperator::Greater], span)?;
		// An exchange keeps both items live, including resources with a destructor.
		let exchange = Value::new(
			ExpressionKind::Call {
				callee: Callee::Builtin(Builtin::ArraySwap),
				arguments: vec![
					array.expression.clone(),
					previous.expression.clone(),
					at(cursor).expression,
				],
			},
			Type::Void,
			span,
		);
		let swap = Block {
			statements: vec![
				Statement::Expression(exchange.expression),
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
				end: Some(Box::new(
					self.length_for(LengthUse::Walk, array, span).expression,
				)),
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
			parallel: None,
		};
		Some(void_block(vec![visit], Effects::NONE, span))
	}
}
