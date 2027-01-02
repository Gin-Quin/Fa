//! The items that `push` and `add` receive, by the rules of a variadic parameter: values, and
//! collections that are spread. They go in once the last argument has run, without a list in between.

use fa_parser::SourceSpan;

use crate::array_methods::void_block;
use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, ArrayStorage, Builtin, Callee, ComparisonOperator, Expression,
	ExpressionKind, Integer, Statement, Target, Type,
};
use crate::codes;
use crate::facts::{Bound, Proof, Side};
use crate::field_facts::FieldChange;
use crate::intervals::{Interval, arithmetic};
use crate::iteration::place;
use crate::references::{Change, returns_selection};
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::{Effects, Value, Wants};

/// An item, or a collection that gives each of its own.
struct Addition {
	value: Value,
	is_spread: bool,
}

impl<'tree> Checker<'tree> {
	/// Whether the call adds one item, which it gives itself.
	pub(crate) fn adds_one(&self, arguments: &[usize]) -> bool {
		matches!(arguments, &[argument] if syntax::spread(self.tree, argument).is_none())
	}

	/// Whether a collection of these items can give them without any code for each one.
	pub(crate) fn keeps_form(&mut self, given: Type, item: Type) -> bool {
		if given == item {
			return true;
		}
		let [target, source] = [item, given].map(|ty| self.types.array(ty));
		let types = &self.types;
		types.accepts(target, source)
			&& !types.changes_records(given, item)
			&& !types.holds_function(given)
			&& !types.holds_task(given)
			&& !types.holds_lent(given)
	}

	/// `items.push(first, ...others)`, and `pool.add(first, ...others)`, which gives no place.
	pub(crate) fn add_items(
		&mut self,
		body: &mut Body<'tree>,
		mut collection: Value,
		name: &str,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let ty = collection.value_type();
		let Type::Array(id) = ty else {
			unreachable!("an array or a pool")
		};
		let mut statements = Vec::new();
		let root = self.mutable_receiver(body, &mut collection, name, &mut statements)?;
		let path = self.writable_path(body, &mut collection.expression, &mut statements)?;
		let mut effects = collection.effects;
		let mut additions: Vec<Addition> = Vec::with_capacity(arguments.len());
		for position in 0..arguments.len() {
			let (next, ran) = body.selecting(|body, mark| {
				let receiver = &collection.expression;
				let next = self.addition(
					body,
					(receiver, ty, name),
					(arguments, position, span),
					&mut statements,
				)?;
				// A collection that waits for the last argument keeps its place and its items.
				for held in additions.iter().filter(|addition| addition.is_spread) {
					let (held, later) = (&held.value.expression, self.span(arguments[position]));
					self.check_held(body, held, mark, later)?;
					if body.rewrites(&self.types, mark, held) {
						self.report_held(later);
						return None;
					}
				}
				Some(next)
			})?;
			effects = effects.then(ran);
			if !effects.completes {
				return Some(Value::stopped(statements, effects, span));
			}
			additions.extend(next);
		}
		self.measure(body, &mut collection);
		let length = collection.side();
		let (added, count) = self.added(body, &mut additions, span)?;
		let is_fresh = (additions.iter())
			.all(|addition| self.is_fresh(body, &addition.value.expression))
			&& self.holds_fresh(body, root);
		let mut puts = Vec::with_capacity(additions.len() + 1);
		// A block that grows once holds them all. The other targets find the room themselves.
		if additions.len() > 1
			&& id.storage == ArrayStorage::Dynamic
			&& self.target == Target::Native
		{
			let room = change(Builtin::ArrayReserve, &collection, count.clone());
			puts.push(room);
		}
		for Addition { value, is_spread } in additions {
			puts.push(match is_spread {
				true => change(Builtin::ArrayAppend, &collection, value),
				false => {
					let put = self.put_item(collection.clone(), value, span);
					Statement::Expression(put.expression)
				}
			});
		}
		match id.capacity() {
			Some(capacity) => {
				let add = void_block(puts, Effects::NONE, span);
				let add = self.with_room(body, &collection, capacity, (added, count), add, span)?;
				effects = effects.then(add.effects);
				statements.push(Statement::Expression(add.expression));
			}
			None => statements.append(&mut puts),
		}
		let change = match id.keeps_places() {
			true => Change::RetainItems,
			false => Change::Payload,
		};
		self.check_change(body, root, &path, span, change)?;
		if is_fresh {
			body.facts.set_fresh(root, true);
		}
		self.change_fields(body, root, &path, FieldChange::Contents, span);
		if let Some(slot) = self.length_slot(body, root, &path, ty, span) {
			let length = body.facts.resolve(length);
			let longer = match added.minimum == added.maximum {
				true => length.plus(added.minimum),
				false => {
					let sum = arithmetic(ArithmeticOperator::Add, length.interval, added);
					Side::within(sum.within_lengths())
				}
			};
			body.facts.assign(slot, longer);
			self.sync_aliases(body, slot, None);
		}
		Some(void_block(statements, effects, span))
	}

	/// Evaluates an argument. A collection without items adds nothing.
	fn addition(
		&mut self,
		body: &mut Body<'tree>,
		(receiver, ty, name): (&Expression, Type, &str),
		(arguments, position, span): (&[usize], usize, SourceSpan),
		statements: &mut Vec<Statement>,
	) -> Option<(Option<Addition>, Effects)> {
		let item = self.types.array_item(ty)?;
		let argument = arguments[position];
		let Some(source) = syntax::spread(self.tree, argument) else {
			let given = match syntax::supplied_argument(self.tree, argument) {
				Some((key, _)) if arguments.len() > 1 => {
					let message = format!("Give the items of `{name}` by position");
					self.error(codes::NAMED_VARIADIC, message, key.span());
					return None;
				}
				Some(_) => self.single_argument(name, span, arguments, "item")?,
				None => argument,
			};
			let parameters = [("item", item)];
			let positions = vec![(0, given)];
			let receiver = Some(receiver);
			let (mut values, effects) =
				self.change_arguments(body, receiver, name, &parameters, positions, statements)?;
			let addition = values.pop().map(|value| Addition {
				value,
				is_spread: false,
			});
			return Some((addition, effects));
		};
		let array = self.types.array(item);
		let wants = match syntax::view(self.tree, source) {
			View::List(_) => Wants::Type(array),
			_ => Wants::Value,
		};
		let mut value = self.value(body, source, wants)?;
		let effects = value.effects;
		let given = match effects.completes {
			true => self.spread_as(&value, item)?,
			false => Type::Never,
		};
		if given == Type::Never {
			statements.push(Statement::Expression(value.expression));
			return Some((None, effects));
		}
		if !self.keeps_form(given, item) {
			value = self.collect_items(body, value, array)?;
		}
		let (mut read, copies) = value.clone().copy_source();
		if !copies {
			let message = format!(
				"`{name}` changes the collection that gives these items. Spread a copy of it, with `...copy`"
			);
			self.check_alias(body, receiver, &read.expression, message)?;
		}
		// Nothing changes the place of a copy between the last argument and the call, but the call.
		let is_last = position + 1 == arguments.len();
		let is_shared = self
			.shared_place(body, receiver, &read.expression)
			.is_some();
		let is_kept = copies && (is_shared || !is_last);
		if is_kept || place(&read.expression, None).is_none() {
			let (ty, at) = (value.value_type(), value.span());
			let local = self.bind_argument(body, ty, value, statements)?;
			value = self.whole_argument(body, local, ty, at)?;
		} else {
			if returns_selection(&read.expression) {
				// The call that gives the place runs once, before the next argument.
				let at = read.span();
				let local = self.lend_place(body, read, statements)?;
				read = self.local_value(body, local, at)?;
			} else {
				self.place_path(body, &mut read.expression, statements, false)?;
			}
			value = if copies { read.copied() } else { read };
		}
		let addition = Addition {
			value,
			is_spread: true,
		};
		Some((Some(addition), effects))
	}

	/// How many items the arguments add, as they are once the last one has run.
	fn added(
		&mut self,
		body: &mut Body<'tree>,
		additions: &mut [Addition],
		span: SourceSpan,
	) -> Option<(Interval, Value)> {
		let integer = Type::Integer(self.integer());
		let items = additions.iter().filter(|addition| !addition.is_spread);
		let mut count = Value::integer(Integer::from(items.count() as i64), integer, span);
		for addition in additions.iter_mut().filter(|addition| addition.is_spread) {
			let mut source = addition.value.clone().copy_source().0;
			self.measure(body, &mut source);
			let length = self.length(source, span);
			count = self.binary(
				body,
				ArithmeticOperator::Add,
				count,
				length,
				Wants::Type(integer),
			)?;
		}
		Some((count.side().interval.within_lengths(), count))
	}

	/// Adds the items when the inline array has room for all of them, else fails before the first.
	fn with_room(
		&mut self,
		body: &mut Body<'tree>,
		array: &Value,
		capacity: u32,
		(added, count): (Interval, Value),
		add: Value,
		span: SourceSpan,
	) -> Option<Value> {
		let room = |count: Integer| Bound {
			left: array.side(),
			right: Side::within(Interval::exact(capacity)),
			maximum: -count,
		};
		if body.facts.prove(room(added.maximum)) == Proof::Always {
			return Some(add);
		}
		if body.facts.prove(room(added.minimum)) == Proof::Never {
			let message = match added.minimum == Integer::ONE {
				true => format!(
					"This inline array is full ({capacity} items). Remove an item or increase its capacity"
				),
				false => format!(
					"This inline array has no room for {} more items ({capacity} items at most). Remove some or increase its capacity",
					added.minimum
				),
			};
			self.error(codes::INLINE_FULL, message, span);
			return None;
		}
		// The handler sees the previous length. Only the successful path learns room.
		let integer = Type::Integer(self.integer());
		let length = self.length(array.clone(), array.span());
		let (length, limit) = match added.minimum == added.maximum {
			true => (
				length,
				Integer::from(capacity) + Integer::ONE - added.minimum,
			),
			false => {
				let operator = ArithmeticOperator::Add;
				let sum = self.binary(body, operator, length, count, Wants::Type(integer))?;
				(sum, Integer::from(capacity) + Integer::ONE)
			}
		};
		let limit = Value::integer(limit, integer, span);
		let fits = self.compared(vec![length, limit], &[ComparisonOperator::Less], span)?;
		let failure = self.operation_failure(body, "push", "CapacityError", Vec::new(), span)?;
		body.facts.learn(room(added.minimum));
		Some(Value::choice(fits, add, failure, Type::Void, span))
	}
}

/// An operation that gives nothing.
pub(crate) fn change(builtin: Builtin, collection: &Value, value: Value) -> Statement {
	let kind = ExpressionKind::Call {
		callee: Callee::Builtin(builtin),
		arguments: vec![collection.expression.clone(), value.expression],
	};
	let call = Value::new(kind, Type::Void, collection.span());
	Statement::Expression(call.expression)
}
