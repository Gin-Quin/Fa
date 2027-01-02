//! The methods of a pool that name its elements. An element has no position: `add` gives a place
//! of it, and a place of it tells which one leaves.

use fa_parser::SourceSpan;

use crate::array_methods::Change as ArrayChange;
use crate::check::Checker;
use crate::checked::{
	Block, Builtin, Callee, ExpressionKind, IndexInput, Integer, LocalId, PathStep, Statement, Type,
};
use crate::codes;
use crate::field_facts::FieldChange;
use crate::iteration::place;
use crate::references::Change;
use crate::relations::slot_of;
use crate::scopes::Body;
use crate::table_methods::table_put;
use crate::values::{Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	/// Puts one more item in a collection that the compiler fills.
	pub(crate) fn put_item(&self, collection: Value, item: Value, span: SourceSpan) -> Value {
		match collection.value_type() {
			Type::Table(_) => table_put(collection, item, span),
			ty if ty.is_pool() => self.pool_put(collection, item, span),
			_ => ArrayChange::Push.call(vec![collection, item], Type::Void, span),
		}
	}

	/// Gives the slot of the new item.
	fn pool_put(&self, pool: Value, item: Value, span: SourceSpan) -> Value {
		let effects = pool.effects.then(item.effects);
		let kind = ExpressionKind::Call {
			callee: Callee::Builtin(Builtin::PoolAdd),
			arguments: vec![pool.expression, item.expression],
		};
		let slot = Type::Integer(self.integer());
		Value::new(kind, slot, span).with(None, effects.then(Effects::effect(false, true)))
	}

	/// `add` gives the place of the new element, when there is one. Code that reads a value there
	/// copies it.
	pub(crate) fn pool_add(
		&mut self,
		body: &mut Body<'tree>,
		mut pool: Value,
		arguments: &[usize],
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		if !self.adds_one(arguments) {
			return self.add_items(body, pool, "add", arguments, span);
		}
		let ty = pool.value_type();
		let item = self.types.collection_item(ty)?;
		let is_temporary = place(&pool.expression, None).is_none();
		if wants == Wants::Reference && is_temporary {
			let message = "Bind the pool before borrowing its new element";
			self.error(codes::EXPECTED_PLACE, message, pool.span());
			return None;
		}
		let parameters = [("value", item)];
		let positions = self.positions("add", span, arguments, &parameters, |_| false)?;
		let given = match positions.as_slice() {
			&[(_, argument)] => self.given_sides(item, argument)?,
			_ => Vec::new(),
		};
		let mut statements = Vec::new();
		let (root, path) = if is_temporary || wants == Wants::Discard {
			self.pool_place(body, &mut pool, "add", &mut statements)?
		} else {
			let mut path = Vec::new();
			place(&pool.expression, Some(&mut path));
			(self.mutable_root(body, &pool, "add")?, path)
		};
		let mut effects = pool.effects;
		let (mut values, ran) = self.change_arguments(
			body,
			Some(&pool.expression),
			"add",
			&parameters,
			positions,
			&mut statements,
		)?;
		effects = effects.then(ran);
		if !effects.completes {
			return Some(Value::stopped(statements, effects, span));
		}
		let place = (&pool, (root, path.as_slice()));
		let (targets, ran) = self.given_targets(body, place, given, &mut statements)?;
		effects = effects.then(ran);
		if !effects.completes {
			return Some(Value::stopped(statements, effects, span));
		}
		let value = values.remove(0);
		let is_fresh = self.is_fresh(body, &value.expression) && self.holds_fresh(body, root);
		self.check_change(body, root, &path, span, Change::RetainItems)?;
		if is_fresh {
			body.facts.set_fresh(root, true);
		}
		self.pool_resized(body, (root, &path), &mut pool, 1);
		effects = effects.then(Effects::effect(false, true));
		let is_discarded = wants == Wants::Discard;
		if is_discarded && targets.is_empty() {
			let put = self.pool_put(pool, value, span);
			statements.push(Statement::Expression(put.expression));
			return Some(block(statements, None, effects, span));
		}
		let source = body.searched(&pool)?;
		let mut slot = if is_discarded {
			self.pool_put(pool.clone(), value, span)
		} else {
			let held = Value::new(ExpressionKind::Local(source), ty, span);
			self.pool_put(held, value, span)
		};
		if !targets.is_empty() {
			slot = held_slot(body, slot, &mut statements)?;
			self.link_given(body, &slot, targets, &mut statements)?;
			if is_discarded {
				return Some(block(statements, None, effects, span));
			}
		}
		let slot = block(statements, Some(slot), effects, span);
		let mut element = pool.indexed(Some(IndexInput::Within(source)), slot, item, span);
		element.index_facts(body.facts.references.added());
		Some(element)
	}

	/// `delete` and `take` receive a place of the element.
	pub(crate) fn pool_remove(
		&mut self,
		body: &mut Body<'tree>,
		mut pool: Value,
		name: &str,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let argument = self.single_argument(name, span, arguments, "element")?;
		let mut statements = Vec::new();
		let (root, path) = self.pool_place(body, &mut pool, name, &mut statements)?;
		let element = self.place_value(body, argument)?;
		let mut effects = pool.effects.then(element.effects);
		if !effects.completes {
			return Some(Value::stopped(statements, effects, span));
		}
		let element_span = element.span();
		let element = match element.expression.kind {
			ExpressionKind::Local(local) => local,
			_ if place(&element.expression, None).is_some() => {
				self.lend_place(body, element, &mut statements)?
			}
			_ => return self.no_element(element_span),
		};
		self.check_reference(body, element, element_span)?;
		self.check_designation(body, element, element_span)?;
		if !body.proves_owner(&self.types, root, &path, element, &[])
			|| !self.names_element(body, element)
		{
			return self.no_element(element_span);
		}
		let item = self.types.collection_item(pool.value_type())?;
		// The engines find an object again from its place alone.
		if !matches!(item, Type::Object(_)) {
			self.check_own_element(body, (element, &[]), element_span)?;
		}
		let linked = self.linked_by(body, (root, &path), (pool.value_type(), span))?;
		self.check_change(body, element, &[], span, Change::Element)?;
		self.pool_resized(body, (root, &path), &mut pool, -1);
		let designated = Value::new(ExpressionKind::Local(element), item, element_span);
		let integer = Type::Integer(self.integer());
		let mut slot = slot_of(pool.clone(), designated, integer, span);
		if !linked.is_empty() {
			slot = held_slot(body, slot, &mut statements)?;
			self.end_links(body, &linked, &slot, &mut statements)?;
		}
		let (change, result) = match name {
			"take" => (ArrayChange::Take, item),
			_ => (ArrayChange::Delete, Type::Void),
		};
		let removed = change.call(vec![pool, slot], result, span);
		effects = effects.then(removed.effects);
		if result == Type::Void {
			statements.push(Statement::Expression(removed.expression));
			return Some(block(statements, None, effects, span));
		}
		Some(block(statements, Some(removed), effects, span))
	}

	fn no_element(&mut self, span: SourceSpan) -> Option<Value> {
		self.error(
			codes::DEPENDENT_ARGUMENT,
			"Pass a reference to an element of this pool, such as the one that `add` or `find` gives",
			span,
		);
		None
	}

	/// Whether the local designates whole elements of a pool.
	pub(crate) fn names_element(&self, body: &Body, local: LocalId) -> bool {
		let (_, paths) = body.expand_paths(&self.types, local, &[]);
		(paths.iter()).all(|path| matches!(path.last(), Some(PathStep::Index(..))))
	}

	/// The mutable place of the pool, whose indices are read once.
	fn pool_place(
		&mut self,
		body: &mut Body<'tree>,
		pool: &mut Value,
		name: &str,
		statements: &mut Vec<Statement>,
	) -> Option<(LocalId, Vec<PathStep>)> {
		let root = self.mutable_receiver(body, pool, name, statements)?;
		let path = self.writable_path(body, &mut pool.expression, statements)?;
		Some((root, path))
	}

	fn pool_resized(
		&mut self,
		body: &mut Body<'tree>,
		(root, path): (LocalId, &[PathStep]),
		pool: &mut Value,
		difference: i64,
	) {
		let (ty, span) = (pool.value_type(), pool.span());
		self.measure(body, pool);
		let size = body.facts.resolve(pool.side());
		self.change_fields(body, root, path, FieldChange::Contents, span);
		if let Some(slot) = self.length_slot(body, root, path, ty, span) {
			let mut size = size;
			// The element that leaves was there.
			size.interval.minimum = size.interval.minimum.max(Integer::from(-difference));
			body.facts
				.assign(slot, size.plus(Integer::from(difference)));
			self.sync_aliases(body, slot, None);
		}
	}
}

fn block(
	statements: Vec<Statement>,
	result: Option<Value>,
	effects: Effects,
	span: SourceSpan,
) -> Value {
	if statements.is_empty()
		&& let Some(result) = result
	{
		return result.with(None, effects);
	}
	let ty = result.as_ref().map_or(Type::Void, Value::value_type);
	let block = Block {
		statements,
		result: result.map(|value| Box::new(value.expression)),
	};
	Value::new(ExpressionKind::Sequence(block), ty, span).with(None, effects)
}

/// Computes a slot once, for the calls that need it.
fn held_slot(body: &mut Body, slot: Value, statements: &mut Vec<Statement>) -> Option<Value> {
	let (ty, span) = (slot.value_type(), slot.span());
	let local = body.temporary(span, ty)?;
	let value = slot.expression;
	statements.push(Statement::Declare { local, value });
	Some(Value::new(ExpressionKind::Local(local), ty, span))
}
