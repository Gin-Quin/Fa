//! Operations on a mutable collection. The receiver is a place, its indices
//! are bound before the arguments, and the length changes only on success.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	ArrayId, Block, Builtin, Callee, ComparisonOperator, ExpressionKind, Integer, LocalId,
	Statement, Type,
};
use crate::codes;
use crate::facts::{Bound, Proof, Side};
use crate::indices::Bounds;
use crate::intervals::Interval;
use crate::iteration::place_root;
use crate::scopes::{Body, LocalKind};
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
			_ => return None,
		})
	}

	fn parameters(self) -> &'static [&'static str] {
		match self {
			Self::Push => &["item"],
			Self::Insert => &["index", "item"],
			Self::Delete | Self::Take => &["index"],
			Self::Reserve => &["additional"],
			Self::Pop | Self::Clear => &[],
		}
	}

	fn builtin(self) -> Builtin {
		match self {
			Self::Push => Builtin::ArrayPush,
			Self::Insert => Builtin::ArrayInsert,
			Self::Delete => Builtin::ArrayDelete,
			Self::Take => Builtin::ArrayTake,
			Self::Pop => Builtin::ArrayPop,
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
			Self::Reserve => return,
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
	pub fn change_array(
		&mut self,
		body: &mut Body<'tree>,
		mut array: Value,
		(method, mark): (Change, usize),
		name: &str,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		if matches!(method, Change::Reserve | Change::Insert)
			&& let Type::Array(id) = array.value_type()
			&& id.capacity.is_some()
		{
			self.error(
				codes::UNKNOWN_MEMBER,
				format!("An inline array has no member `{name}`"),
				span,
			);
			return None;
		}
		self.argument_count(name, span, arguments, method.parameters().iter().copied())?;
		let Some(local) = place_root(&array.expression).filter(|&local| {
			body.local(local)
				.is_some_and(|state| state.kind == LocalKind::Mutable)
		}) else {
			self.error(
				codes::MUTABLE_RECEIVER,
				format!("`{name}` needs a mutable receiver: declare it with `mutable`"),
				array.span(),
			);
			return None;
		};
		let mut statements = Vec::new();
		let path = self.writable_path(body, &mut array.expression, &mut statements)?;
		let mut effects = array.effects;
		let value_type = array.value_type();
		let length = array.side();

		let result = if method == Change::Reserve {
			let mut size = self.integer();
			size.minimum = Integer::ZERO;
			let hint = self.value(body, arguments[0], Wants::Type(Type::Integer(size)))?;
			// The active engines ignore a storage hint but always evaluate its argument.
			effects = effects.then(hint.effects);
			statements.push(Statement::Expression(hint.expression));
			if !effects.completes {
				return Some(Value::stopped(statements, effects, span));
			}
			None
		} else if method == Change::Clear {
			let empty = Value::new(ExpressionKind::Array(Vec::new()), value_type, span);
			statements.push(Statement::Assign {
				local,
				path: path.clone(),
				value: empty.expression,
			});
			None
		} else {
			let Type::Array(id) = value_type else {
				unreachable!("array operation")
			};
			let call = self.array_call(body, array, id, (method, name), arguments, span)?;
			if !call.effects.completes {
				statements.push(Statement::Expression(call.expression));
				return Some(Value::stopped(statements, call.effects, span));
			}
			Some(call)
		};
		if body.invalidated(mark, local, &path, true) {
			self.error(
				codes::CONFLICTING_CHANGE,
				"An argument changes the receiving collection: evaluate it before the method call",
				span,
			);
			return None;
		}
		self.check_write(body, local, &path, span)?;
		// On a narrowed union the local records the alternative, never its payload length.
		if path.is_empty() && matches!(body.local(local)?.value_type, Some(Type::Array(_))) {
			method.update_length(body, local, length);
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

	fn array_call(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		id: ArrayId,
		(method, name): (Change, &str),
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let item = self.types.item_type(id);
		let mut args = Vec::new();
		if matches!(method, Change::Insert | Change::Delete | Change::Take) {
			let index = self.value(
				body,
				arguments[0],
				Wants::Type(Type::Integer(self.integer())),
			)?;
			if !index.effects.completes {
				return Some(index.after(array).at(span));
			}
			let length = self.length(array.clone(), array.span());
			let bounds = Bounds::new(body, length.side(), index.side(), method == Change::Insert);
			let position = self.checked_position(body, length, index, bounds, name)?;
			args.push(position);
		}
		if matches!(method, Change::Push | Change::Insert) {
			let value = self.value(body, *arguments.last()?, Wants::Type(item))?;
			if value.effects.completes
				&& let Some(capacity) = id.capacity
			{
				return self.inline_push(body, array, capacity, value, span);
			}
			args.push(value);
		}
		args.insert(0, array);
		let result = match method {
			Change::Take => item,
			Change::Pop => self.optional(item),
			_ => Type::Void,
		};
		Some(method.call(args, result, span))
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
		// Construct the argument before entering the method, even on failure.
		// The handler sees the previous length. Only the successful path learns room.
		let source = item.span();
		self.capture(body, item, span, true, |checker, body, local| {
			let item = checker.local_value(body, local, source)?;
			let limit = Value::integer(capacity.into(), Type::Integer(checker.integer()), span);
			let length = checker.length(array.clone(), array.span());
			let fits = checker.compared(vec![length, limit], &[ComparisonOperator::Less], span)?;
			let failure =
				checker.operation_failure(body, "push", "CapacityError", Vec::new(), span)?;
			body.facts.learn(room);
			let push = Change::Push.call(vec![array, item], Type::Void, span);
			Some(Value::choice(fits, push, failure, Type::Void, span))
		})
	}
}

fn void_block(statements: Vec<Statement>, effects: Effects, span: SourceSpan) -> Value {
	Value::new(
		ExpressionKind::Do(Block {
			statements,
			result: None,
		}),
		Type::Void,
		span,
	)
	.with(None, effects.then(Effects::effect(false, true)))
}
