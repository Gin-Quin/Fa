//! An array local names its length in the facts (design/checker.md, section 5.24).

use fa_parser::SourceSpan;

use crate::access::IndexFacts;
use crate::callbacks::Traversal;
use crate::check::Checker;
use crate::checked::{
	ArrayId, ArrayStorage, ExpressionKind, Index, IndexInput, IntegerBase, LengthUse, LocalId, Type,
};
use crate::codes;
use crate::constants::ConstantError;
use crate::facts::{Proof, Side};
use crate::indices::Bounds;
use crate::intervals::Interval;
use crate::iteration::place;
use crate::iterators::Chain;
use crate::list_items::ListItems;
use crate::scopes::Body;
use crate::values::{Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	pub fn inline_array(&mut self, arguments: &[usize], span: SourceSpan) -> Option<Type> {
		let [item, bound] = arguments else {
			self.error(
				codes::INLINE_CAPACITY,
				"Write an item type and a capacity, as in `InlineArray<Integer, 4>`",
				span,
			);
			return None;
		};
		let item = self.written_type(*item, false)?;
		let capacity = match self.constant_integer(*bound, IntegerBase::Integer) {
			Ok(value) => u32::try_from(value).ok(),
			Err(ConstantError::Reported) => return None,
			Err(ConstantError::Invalid) => None,
		};
		let Some(capacity) = capacity else {
			self.error(
				codes::INLINE_CAPACITY,
				"An inline capacity must be a constant integer from 0 to 4294967295",
				self.span(*bound),
			);
			return None;
		};
		Some(
			self.types
				.array_with_storage(item, ArrayStorage::Inline(capacity)),
		)
	}

	/// A collection of these items. A columnar stores one column for each field.
	pub(crate) fn checked_array(
		&mut self,
		item: Type,
		storage: ArrayStorage,
		span: SourceSpan,
	) -> Option<Type> {
		use ArrayStorage::{Columnar, GrowingColumnar, GrowingPool, Pool};
		let pool = match storage {
			Columnar => Pool,
			GrowingColumnar => GrowingPool,
			_ => return Some(self.types.array_with_storage(item, storage)),
		};
		if !matches!(item, Type::Object(_)) {
			let message = format!(
				"A `{}` stores the fields of objects apart, and {} has none: use a `{}`",
				storage.name(),
				self.describe(item),
				pool.name(),
			);
			self.error(codes::ITEM_WITHOUT_FIELDS, message, span);
			return None;
		}
		Some(self.types.array_with_storage(item, storage))
	}

	/// Each item goes into the expected item type. Without one the items join like branches.
	pub fn array_literal(
		&mut self,
		body: &mut Body<'tree>,
		items: ListItems,
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let target = match wants.value() {
			Wants::Type(ty) if let Some(id) = self.types.array_id(ty) => Some(Type::Array(id)),
			Wants::Type(ty) => {
				let mut tables = self
					.types
					.members(&ty)
					.iter()
					.copied()
					.filter(|ty| matches!(ty, Type::Table(_)));
				let first = tables.next();
				if tables.next().is_some() {
					self.error(
						codes::AMBIGUOUS_COLLECTION,
						"Several collections are possible here. Choose one with Set.from or Map.from",
						span,
					);
					return None;
				}
				first
			}
			Wants::ArraySource(ty) => Some(ty),
			_ => None,
		};
		self.list_literal(body, items, span, target, None)
	}

	pub(crate) fn spread_type(&mut self, value: &Value) -> Option<Type> {
		let item = self.types.collection_item(value.value_type());
		if item.is_none() {
			self.error(
				codes::INVALID_SPREAD,
				"A spread requires a collection",
				value.span(),
			);
		}
		item
	}

	/// The type of the items that a collection gives to a receiver of this type.
	pub(crate) fn spread_as(&mut self, value: &Value, item: Type) -> Option<Type> {
		let given = self.spread_type(value)?;
		if !self.types.accepts(item, given) {
			let message = "Spread a collection with compatible elements";
			self.error(codes::TYPE_MISMATCH, message, value.span());
			return None;
		}
		Some(given)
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
		self.length_for(LengthUse::Value, array, span)
	}

	pub(crate) fn length_for(&self, purpose: LengthUse, array: Value, span: SourceSpan) -> Value {
		// A pool walks its free slots too, and nothing says how many it has.
		let side = match array.value_type().is_pool() && purpose == LengthUse::Walk {
			true => Side::within(Interval::lengths()),
			false => array.side(),
		};
		let kind = ExpressionKind::Length(Box::new(array.expression), purpose);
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
		index: Value,
		span: SourceSpan,
	) -> Option<Value> {
		let bounds = Bounds::new(body, array.side(), index.side(), false);
		let local = if bounds.needs_length(&index) {
			Some(body.temporary(span, Type::Integer(self.integer()))?)
		} else {
			None
		};
		let mut length = self.length(array.clone(), array.span());
		if let Some(local) = local {
			length.expression.kind = ExpressionKind::Local(local);
			length.effects = Effects::NONE;
		}
		let facts = IndexFacts::selected(body, &index, array.side());
		let position = self.checked_position(body, length, index, bounds, "[]")?;
		let mut item = Value::array_read(array, local, position, self.types.item_type(id), span);
		item.index_facts(facts);
		Some(item)
	}

	/// Whether an index grew or shrank the array in which it then selects an
	/// item. The value takes the new length.
	pub(crate) fn measure_again(&self, body: &mut Body, mark: usize, array: &mut Value) -> bool {
		let mut path = Vec::new();
		let changed = place(&array.expression, Some(&mut path)).is_some_and(|local| {
			body.invalidated(&self.types, mark, local, &path, true)
				&& !body.invalidated(&self.types, mark, local, &path, false)
		});
		if changed {
			self.measure(body, array);
		}
		changed
	}

	/// The length that a held collection has now, after code that may have changed it.
	pub(crate) fn measure(&self, body: &mut Body, collection: &mut Value) {
		let given = self.types.given(&collection.expression);
		let mut path = Vec::new();
		let ty = collection.value_type();
		if matches!(ty, Type::Array(_) | Type::Table(_))
			&& let Some(local) = place(given, Some(&mut path))
		{
			let direct = std::ptr::eq(given, &collection.expression);
			let side = direct
				.then(|| self.length_slot(body, local, &path, ty, collection.span()))
				.flatten()
				.and_then(|slot| body.facts.read(slot));
			collection.interval = side.map(|side| side.interval);
			collection.origin = side.and_then(|side| side.origin);
		}
	}

	/// Find the item after its index has run, in the array as it is then.
	pub(crate) fn changed_array_item(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		id: ArrayId,
		index: Value,
		span: SourceSpan,
	) -> Option<Value> {
		let facts = IndexFacts::selected(body, &index, array.side());
		let index_span = index.span();
		let (source, length) = self.found_length(body, &array)?;
		let position = self.held(body, index, span, |checker, body, local| {
			let index = checker.local_value(body, local, index_span)?;
			let bounds = Bounds::new(body, array.side(), index.side(), false);
			checker.checked_position(body, length, index, bounds, "[]")
		})?;
		let input = Some(IndexInput::Within(source));
		let mut item = array.indexed(input, position, self.types.item_type(id), span);
		item.index_facts(facts);
		Some(item)
	}

	/// The length of an array when its index has run. The array itself is found
	/// once, before the index, and named by the local.
	fn found_length(&self, body: &mut Body, array: &Value) -> Option<(LocalId, Value)> {
		let source = body.searched(array)?;
		let mut found = Value::new(
			ExpressionKind::Local(source),
			array.value_type(),
			array.span(),
		);
		found.interval = array.interval;
		found.origin = array.origin;
		Some((
			source,
			self.length_for(LengthUse::Bound, found, array.span()),
		))
	}

	/// Reuse the callback traversal, recording the first matching position.
	/// The search and the borrow share a receiver on arrays and sets.
	pub fn find_item(
		&mut self,
		body: &mut Body<'tree>,
		collection: Value,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let source = body.searched(&collection)?;
		let saved = Value::new(
			ExpressionKind::Local(source),
			collection.value_type(),
			collection.span(),
		);
		let position = self.traverse_collection(
			body,
			Chain::held(saved, collection.clone()),
			Traversal::FindIndex,
			arguments,
			span,
		)?;
		let result = self.optional(self.types.collection_item(collection.value_type())?);
		Some(collection.indexed(Some(IndexInput::Find(source)), position, result, span))
	}

	/// Keep the receiver as a place. Capture the argument once and use
	/// the same bounds and negative-index rules as a value lookup.
	pub fn array_lookup(
		&mut self,
		body: &mut Body<'tree>,
		mut array: Value,
		id: ArrayId,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let argument = self.single_argument("get", span, arguments, "index")?;
		let integer = Type::Integer(self.integer());
		let index = self.value(body, argument, Wants::Type(integer))?;
		self.measure(body, &mut array);
		let bounds = Bounds::new(body, array.side(), index.side(), false);
		let facts = IndexFacts::selected(body, &index, array.side());
		let (source, length) = self.found_length(body, &array)?;
		let offset = self.held(body, index, span, |checker, body, input| {
			let index = checker.local_value(body, input, span)?;
			let valid = bounds.test(checker, index.clone(), length.clone())?;
			let position = checker.normalized(length, index)?;
			let missing = Value::integer((-1).into(), integer, span);
			Some(match bounds.proof() {
				Proof::Always => position,
				Proof::Never => missing,
				Proof::Unknown => Value::choice(valid, position, missing, integer, span),
			})
		})?;
		let result = self.optional(self.types.item_type(id));
		let mut item = array.indexed(Some(IndexInput::Find(source)), offset, result, span);
		item.index_facts(facts);
		Some(item)
	}

	pub fn array_get(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		id: ArrayId,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let argument = self.single_argument("get", span, arguments, "index")?;
		let index = self.value(body, argument, Wants::Type(Type::Integer(self.integer())))?;
		self.read_at(
			body,
			array,
			index,
			None,
			span,
			|checker, array, position, span| {
				Value::array_read(array, None, position, checker.types.item_type(id), span)
			},
		)
	}
}

impl Value {
	pub fn array_read(
		array: Value,
		length: Option<LocalId>,
		index: Value,
		item: Type,
		span: SourceSpan,
	) -> Self {
		array.indexed(length.map(IndexInput::Length), index, item, span)
	}

	pub(crate) fn index_facts(&mut self, facts: IndexFacts) {
		let ExpressionKind::Index { index, .. } = &mut self.expression.kind else {
			unreachable!()
		};
		index.facts = facts;
	}

	pub(crate) fn indexed(
		self,
		input: Option<IndexInput>,
		index: Value,
		item: Type,
		span: SourceSpan,
	) -> Self {
		let facts = match self.value_type().is_pool() {
			true => IndexFacts::any(),
			false => IndexFacts::at(index.side()),
		};
		let effects = self.effects.then(index.effects);
		let kind = ExpressionKind::Index {
			array: Box::new(self.expression),
			input,
			index: Box::new(Index {
				operand: index.expression,
				facts,
			}),
		};
		Self::new(kind, item, span).with(None, effects)
	}
}
