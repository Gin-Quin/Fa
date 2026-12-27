//! Array methods. For a change, the receiver is a place, its indices
//! are bound before the arguments, and the length changes only on success.

mod order;

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, ArrayId, ArrayStorage, Block, Builtin, Callee, ComparisonOperator,
	Expression, ExpressionKind, Integer, IntegerType, LocalId, Range, Statement, Type,
};
use crate::codes;
use crate::facts::{Bound, Proof, Side};
use crate::field_facts::FieldChange;
use crate::indices::Bounds;
use crate::intervals::Interval;
use crate::references::Change as ReferenceChange;
use crate::scopes::Body;
use crate::values::{Effects, Value, Wants};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Change {
	Push,
	Insert,
	Delete,
	Take,
	Pop,
	Clear,
	Reserve,
	Sort,
	Reverse,
}

impl Change {
	pub fn named(name: &str) -> Option<Change> {
		Some(match name {
			"push" => Self::Push,
			"insert" => Self::Insert,
			"delete" => Self::Delete,
			"take" => Self::Take,
			"pop" => Self::Pop,
			"clear" => Self::Clear,
			"reserve" => Self::Reserve,
			"sortInPlace" => Self::Sort,
			"reverseInPlace" => Self::Reverse,
			_ => return None,
		})
	}

	fn parameters(self, item: Type, integer: IntegerType) -> Vec<(&'static str, Type)> {
		let index = ("index", Type::Integer(integer));
		match self {
			Self::Push => vec![("item", item)],
			Self::Insert => vec![index, ("item", item)],
			Self::Delete | Self::Take => vec![index],
			Self::Reserve => {
				let minimum = Integer::ZERO;
				vec![(
					"additional",
					Type::Integer(IntegerType { minimum, ..integer }),
				)]
			}
			Self::Pop | Self::Clear | Self::Sort | Self::Reverse => vec![],
		}
	}

	fn builtin(self) -> Builtin {
		match self {
			Self::Push => Builtin::ArrayPush,
			Self::Insert => Builtin::ArrayInsert,
			Self::Delete => Builtin::ArrayDelete,
			Self::Take => Builtin::ArrayTake,
			Self::Pop => Builtin::ArrayPop,
			Self::Sort => Builtin::ArraySort,
			Self::Reverse => Builtin::ArrayReverse,
			Self::Clear | Self::Reserve => unreachable!("a store or a storage hint"),
		}
	}

	pub fn call(self, arguments: Vec<Value>, result: Type, span: SourceSpan) -> Value {
		let mut effects = Effects::NONE;
		let arguments = arguments
			.into_iter()
			.map(|value| {
				effects = effects.then(value.effects);
				value.expression
			})
			.collect();
		if !effects.completes {
			return Value::stopped_operands(arguments, effects, span);
		}
		let kind = ExpressionKind::Call {
			callee: Callee::Builtin(self.builtin()),
			arguments,
		};
		Value::new(kind, result, span).with(None, effects.then(Effects::effect(false, true)))
	}

	/// Relate the new length to the old one whenever the change is exact.
	/// A pop of a possibly empty array changes the length by either zero or one.
	fn update_length(self, body: &mut Body, local: LocalId, length: Side) {
		let mut length = body.facts.resolve(length);
		let delta = match self {
			Self::Clear => {
				body.facts.assign(local, Side::within(Interval::exact(0)));
				return;
			}
			Self::Pop if length.interval.minimum == 0 => {
				length.interval.maximum =
					(length.interval.maximum - Integer::ONE).max(Integer::ZERO);
				body.facts.assign(local, Side::within(length.interval));
				return;
			}
			Self::Push | Self::Insert => 1,
			Self::Delete | Self::Take | Self::Pop => -1,
			Self::Reserve | Self::Sort | Self::Reverse => return,
		};
		if delta < 0 && length.interval.minimum == 0 {
			body.facts.learn(Bound {
				left: Side::within(Interval::exact(0)),
				right: length,
				maximum: -Integer::ONE,
			});
			length.interval.minimum = Integer::ONE;
		}
		let next = Side {
			origin: length.origin.map(|origin| origin.plus(delta)),
			interval: length.interval.plus(delta),
		};
		body.facts.assign(local, next);
	}
}

impl<'tree> Checker<'tree> {
	/// Hold the source once and visit each initialized item in order.
	/// Both a converted copy and a sum write only their private accumulator.
	pub(super) fn fold_collection(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		initial: Value,
		step: impl FnOnce(&mut Self, &mut Body<'tree>, LocalId, Value, Value, Value) -> Option<Block>,
	) -> Option<Value> {
		let span = initial.span();
		let target = initial.value_type();
		let effects = value.effects;
		let from = value.value_type();
		let item_type = self.types.collection_item(from)?;
		let mut folded = self.held(body, value, span, |checker, body, local| {
			let integer = Type::Integer(checker.integer());
			let index = body.temporary(span, integer)?;
			let output = body.temporary(span, target)?;

			let source = Value::new(ExpressionKind::Local(local), from, span);
			let start = Value::integer(0.into(), integer, span);
			let end = checker.length(source.clone(), span);
			let range = Range::Direct {
				start: start.expression,
				end: Some(Box::new(end.expression)),
				inclusive: false,
				span,
			};
			let position = Value::new(ExpressionKind::Local(index), integer, span);
			let item = Value::array_read(source, None, position.clone(), item_type, span);

			let result = Value::new(ExpressionKind::Local(output), target, span);
			let next = step(checker, body, output, result.clone(), item, position)?;
			let block = Block {
				statements: vec![
					Statement::Declare {
						local: output,
						value: initial.expression,
					},
					Statement::For {
						local: index,
						code_point: None,
						range: Box::new(range),
						body: next,
						body_completes: true,
					},
				],
				result: Some(Box::new(result.expression)),
			};
			Some(Value::new(ExpressionKind::Sequence(block), target, span))
		})?;
		folded.effects = effects;
		Some(folded)
	}

	/// Zero and each addition have the item's base type, independent
	/// of the type expected at the call site.
	pub fn collection_sum(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		span: SourceSpan,
	) -> Option<Value> {
		self.inferred_type(array.value_type(), array.span())?;
		let item = self.types.collection_item(array.value_type())?;
		let zero = match item {
			Type::BigInt => Value::big_integer(Integer::ZERO, span),
			Type::Percentage => self.percentage(
				Value::integer(Integer::ZERO, Type::Integer(self.integer()), span),
				span,
			)?,
			_ if self.types.only_float_literals(item) => Value::float(0.0, Type::Float, span),
			Type::Float | Type::Float32 => Value::float(0.0, item, span),
			_ if self.types.only_integers(item) => {
				let number = self.types.integer_hull(item)?;
				let base = number.base.whole(self.target);
				if !Interval::of(base).contains(Interval::of(number)) {
					self.error(codes::MIXED_INTEGER_TYPES,
						"No fixed integer base can hold every item of this collection. Convert the items to BigInt before summing them", span);
					return None;
				}
				Value::integer(Integer::ZERO, Type::Integer(base), span)
			}
			_ => {
				self.error(
					codes::NON_NUMERIC_SUM,
					format!(
						"`sum` needs numeric items, but this collection contains values of type `{}`",
						self.type_name(item)
					),
					span,
				);
				return None;
			}
		};
		self.fold_collection(body, array, zero, |checker, body, local, total, item, _| {
			let wants = Wants::Type(total.value_type());
			let value = checker.binary(body, ArithmeticOperator::Add, total, item, wants)?;
			Some(Block {
				statements: vec![Statement::Assign {
					local,
					path: Vec::new(),
					value: value.expression,
				}],
				result: None,
			})
		})
	}

	/// A pure order operation mutates its own copy. Only evaluating the
	/// receiver can affect the caller, and the length is preserved.
	pub fn ordered_copy(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		id: ArrayId,
		method: Change,
		span: SourceSpan,
	) -> Option<Value> {
		if self.types.item_type(id) == Type::Never {
			return Some(array.at(span));
		}
		self.check_order(method, id, span)?;
		let ty = self.types.ordered_array(array.value_type());
		let local = body.temporary(span, ty)?;
		let result = Value::new(ExpressionKind::Local(local), ty, span);
		let operation = method.call(vec![result.clone()], Type::Void, span);
		let array = array.stored_collection(&self.types);
		let block = Block {
			statements: vec![
				Statement::Declare {
					local,
					value: array.expression,
				},
				Statement::Expression(operation.expression),
			],
			result: Some(Box::new(result.expression)),
		};
		let mut copy = Value::new(ExpressionKind::Sequence(block), ty, span)
			.with(array.interval, array.effects);
		copy.origin = array.origin;
		Some(copy)
	}

	fn check_order(&mut self, method: Change, id: ArrayId, span: SourceSpan) -> Option<()> {
		let item = self.types.item_type(id);
		if method == Change::Sort
			&& !item.is_number()
			&& item != Type::String
			&& !self.types.only_integers(item)
			&& self.literal_length(item).is_none()
		{
			self.error(
				codes::UNORDERED_ITEMS,
				format!(
					"The items of type `{}` have no natural order. Sort numbers or strings",
					self.type_name(item)
				),
				span,
			);
			return None;
		}
		Some(())
	}

	pub fn change_array(
		&mut self,
		body: &mut Body<'tree>,
		mut array: Value,
		(method, name): (Change, &str),
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		if matches!(method, Change::Reserve | Change::Insert)
			&& let Type::Array(id) = array.value_type()
			&& id.capacity().is_some()
		{
			self.error(
				codes::UNKNOWN_MEMBER,
				format!("An inline array has no member `{name}`"),
				span,
			);
			return None;
		}
		let mut statements = Vec::new();
		let local = self.mutable_receiver(body, &mut array, name, &mut statements)?;
		let path = self.writable_path(body, &mut array.expression, &mut statements)?;
		let ty = array.value_type();
		let mut effects = array.effects;
		let mut values = Vec::new();
		let custom_order = method == Change::Sort && !arguments.is_empty();
		if !custom_order {
			let item = self.types.array_item(ty).unwrap_or(Type::Never);
			let parameters = method.parameters(item, self.integer());
			let positions = self.positions(name, span, arguments, &parameters, |_| false)?;
			let ran;
			(values, ran) = self.change_arguments(
				body,
				Some(&array.expression),
				name,
				&parameters,
				positions,
				&mut statements,
			)?;
			effects = effects.then(ran);
			if !effects.completes {
				return Some(Value::stopped(statements, effects, span));
			}
			self.measure(body, &mut array);
		}
		let length = array.side();
		let stable = matches!(ty, Type::Array(id)
			if id.storage == ArrayStorage::Growing || id.capacity().is_some());
		let mut change = match method {
			Change::Reserve if stable => ReferenceChange::Capacity,
			Change::Push if stable => ReferenceChange::RetainItems,
			Change::Pop => ReferenceChange::pop(length),
			_ => ReferenceChange::Payload,
		};
		if matches!(method, Change::Insert | Change::Delete | Change::Take) {
			let written = values[0].side();
			let length = self.length(array.clone(), array.span());
			let bounds = Bounds::new(body, length.side(), written, method == Change::Insert);
			let position = self.checked_position(body, length, values.remove(0), bounds, name)?;
			if method != Change::Insert {
				change = ReferenceChange::remove_from(written, position.side());
			}
			values.insert(0, position);
		}
		let is_fresh = values
			.iter()
			.all(|value| self.is_fresh(body, &value.expression));
		let is_fresh = is_fresh && self.holds_fresh(body, local);
		let result = match (method, ty) {
			// The active engines ignore a storage hint, once its argument has run.
			(Change::Reserve, _) => None,
			(Change::Clear, _) => {
				let empty = Value::new(ExpressionKind::Array(Vec::new()), ty, span);
				statements.push(Statement::Assign {
					local,
					path: path.clone(),
					value: empty.expression,
				});
				None
			}
			(Change::Sort, _) if custom_order => {
				let order = self.single_argument(name, span, arguments, "order")?;
				Some(self.sort_by(body, array, order, span)?)
			}
			(_, Type::Array(id)) => Some(self.array_call(body, array, id, method, values, span)?),
			_ => unreachable!("array operation"),
		};
		if let Some(call) = &result
			&& !call.effects.completes
		{
			statements.push(Statement::Expression(call.expression.clone()));
			return Some(Value::stopped(statements, call.effects, span));
		}
		self.check_change(body, local, &path, span, change)?;
		if is_fresh {
			body.facts.set_fresh(local, true);
		}
		if !matches!(method, Change::Reserve | Change::Sort | Change::Reverse) {
			self.change_fields(body, local, &path, FieldChange::Contents, span);
			if let Some(slot) = self.length_slot(body, local, &path, ty, span) {
				method.update_length(body, slot, length);
				self.sync_aliases(body, slot, None);
			}
		}
		let Some(result) = result else {
			return Some(void_block(statements, effects, span));
		};
		if statements.is_empty() {
			return Some(result);
		}
		let mut block = result.into_block();
		statements.append(&mut block.block.statements);
		block.block.statements = statements;
		Some(block.into_value(span))
	}

	/// Evaluate the arguments in the order written. The operation then finds
	/// its place in the receiver as they leave it.
	pub(super) fn change_arguments(
		&mut self,
		body: &mut Body<'tree>,
		changed: Option<&Expression>,
		name: &str,
		parameters: &[(&str, Type)],
		positions: Vec<(usize, usize)>,
		statements: &mut Vec<Statement>,
	) -> Option<(Vec<Value>, Effects)> {
		let mut values = vec![None; parameters.len()];
		let mut effects = Effects::NONE;
		for (position, index) in positions {
			let expected = parameters[position].1;
			let mut value = self.value(body, index, Wants::Type(expected))?;
			if let Some(receiver) = changed {
				self.check_alias(body, receiver, &value.expression, name)?;
			}
			effects = effects.then(value.effects);
			if !effects.completes {
				statements.push(Statement::Expression(value.expression));
				return Some((Vec::new(), effects));
			}
			if !is_constant(&value.expression) {
				let span = value.span();
				let local = self.bind_argument(body, expected, value, statements)?;
				value = self.whole_argument(body, local, expected, span)?;
			}
			values[position] = Some(value);
		}
		Some((values.into_iter().collect::<Option<_>>()?, effects))
	}

	fn array_call(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		id: ArrayId,
		method: Change,
		mut values: Vec<Value>,
		span: SourceSpan,
	) -> Option<Value> {
		self.check_order(method, id, span)?;
		let item = self.types.item_type(id);
		if method == Change::Push
			&& let Some(capacity) = id.capacity()
		{
			return self.inline_push(body, array, capacity, values.remove(0), span);
		}
		let result = match method {
			Change::Take => item,
			Change::Pop => self.optional(item),
			_ => Type::Void,
		};
		values.insert(0, array);
		Some(method.call(values, result, span))
	}

	fn inline_push(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		capacity: u32,
		item: Value,
		span: SourceSpan,
	) -> Option<Value> {
		let room = Bound {
			left: array.side(),
			right: Side::within(Interval::exact(capacity)),
			maximum: -Integer::ONE,
		};
		match body.facts.prove(room) {
			Proof::Always => return Some(Change::Push.call(vec![array, item], Type::Void, span)),
			Proof::Never => {
				self.error(
					codes::INLINE_FULL,
					format!(
						"This inline array is full ({capacity} items). Remove an item or increase its capacity"
					),
					span,
				);
				return None;
			}
			Proof::Unknown => {}
		}
		// The handler sees the previous length. Only the successful path learns room.
		let limit = Value::integer(capacity.into(), Type::Integer(self.integer()), span);
		let length = self.length(array.clone(), array.span());
		let fits = self.compared(vec![length, limit], &[ComparisonOperator::Less], span)?;
		let failure = self.operation_failure(body, "push", "CapacityError", Vec::new(), span)?;
		body.facts.learn(room);
		let push = Change::Push.call(vec![array, item], Type::Void, span);
		Some(Value::choice(fits, push, failure, Type::Void, span))
	}
}

fn is_constant(expression: &Expression) -> bool {
	matches!(
		expression.kind,
		ExpressionKind::Integer(_)
			| ExpressionKind::BigInt(_)
			| ExpressionKind::Float(_)
			| ExpressionKind::Boolean(_)
			| ExpressionKind::String(_)
			| ExpressionKind::None
	)
}

fn void_block(statements: Vec<Statement>, effects: Effects, span: SourceSpan) -> Value {
	Value::new(
		ExpressionKind::Sequence(Block {
			statements,
			result: None,
		}),
		Type::Void,
		span,
	)
	.with(None, effects.then(Effects::effect(false, true)))
}
