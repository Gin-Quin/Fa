//! An array local names its length in the facts (design/checker.md, section 5.24).

use fa_parser::SourceSpan;

use crate::array_methods::Change;
use crate::check::Checker;
use crate::checked::{
	ArrayId, ArrayStorage, Block, ExpressionKind, IndexInput, IntegerBase, LocalId, Statement,
	TableKind, Type,
};
use crate::codes;
use crate::constants::ConstantError;
use crate::indices::Bounds;
use crate::intervals::Interval;
use crate::iteration::place;
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::{Effects, Value, Wants, Way};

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
			Err(ConstantError::Limit) => return None,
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

	/// Each item goes into the expected item type. Without one the items join like branches.
	pub fn array_literal(
		&mut self,
		body: &mut Body<'tree>,
		items: &[usize],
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

	pub(crate) fn list_literal(
		&mut self,
		body: &mut Body<'tree>,
		items: &[usize],
		span: SourceSpan,
		target: Option<Type>,
		infer: Option<TableKind>,
	) -> Option<Value> {
		let expected = target.and_then(|ty| self.types.collection_item(ty));
		let wants = expected.map_or(Wants::Value, Wants::Type);
		let mut joined = None;
		let mut values = Vec::with_capacity(items.len());
		let mut length = Interval::exact(0);
		let mut effects = Effects::NONE;
		for &index in items {
			let spread = syntax::spread(self.tree, index);
			let (index, wants) = match spread {
				Some(index) => {
					let source = match expected {
						Some(ty) if matches!(syntax::view(self.tree, index), View::List(_)) => {
							Wants::Type(self.types.array(ty))
						}
						_ => Wants::Value,
					};
					(index, source)
				}
				None => (index, wants),
			};
			// An item is stored at once, but a spread value is read with the list.
			let held = values.iter().filter(|(spread, _)| *spread);
			let held = held.map(|(_, value): &(bool, Value)| &value.expression);
			let value = self.after_arguments(body, held, |checker, body| {
				checker.value(body, index, wants)
			})?;
			effects = effects.then(value.effects);
			if !effects.completes {
				values.push((false, value));
				return Some(Value::stopped_operands(
					values.into_iter().map(|(_, value)| value.expression),
					effects,
					span,
				));
			}
			let way = if spread.is_some() {
				let ty = self.spread_type(&value)?;
				let size = value.side().interval;
				length.minimum += size.minimum;
				length.maximum += size.maximum;
				Way {
					value_type: (ty != Type::Never).then_some(ty),
					is_literal: false,
					interval: Interval::of_type(ty),
					span: value.span(),
				}
			} else {
				if value.value_type() == Type::Void {
					self.error(
						codes::VOID_VALUE,
						"This expression gives no value for the array item",
						value.span(),
					);
					return None;
				}
				length = length.plus(1);
				Way::of_value(&value)
			};
			if expected.is_none() && way.value_type.is_some() {
				joined = Some(match joined {
					None => way,
					Some(previous) => self.join(previous, way, wants)?,
				});
			}
			values.push((spread.is_some(), value));
		}
		if let Some(Type::Array(id)) = target
			&& let ArrayStorage::Inline(limit) = id.storage
			&& length.maximum > i128::from(limit)
		{
			self.error(
				codes::INLINE_FULL,
				format!("The items of this literal must fit the inline capacity of {limit}"),
				span,
			);
			return None;
		}
		let item = expected
			.or_else(|| joined?.value_type)
			.unwrap_or(Type::Never);
		if expected.is_none() {
			values = values
				.into_iter()
				.map(|(spread, mut value)| {
					if !spread {
						value.expression = self.joined_record(body, value.expression, item)?;
					}
					Some((spread, value))
				})
				.collect::<Option<_>>()?;
		}
		let ty = match (target, infer) {
			(Some(ty), _) => ty,
			(None, Some(kind)) => {
				let array = self.types.array(item);
				self.inferred_type(array, span)?;
				self.checked_table(item, kind, span)?
			}
			_ => self.types.array(item),
		};
		let origin = if let Type::Table(id) = ty
			&& id.is_map()
		{
			let entries = values
				.iter()
				.filter(|(spread, _)| !spread)
				.map(|(_, v)| &v.expression);
			Some(self.map_literal_keys(body, entries, id)?)
		} else {
			None
		};
		let kind = if values.iter().any(|(spread, _)| *spread) {
			self.spread_items(body, values, ty, span, Self::append_items)?
		} else {
			ExpressionKind::Array(
				values
					.into_iter()
					.map(|(_, value)| value.expression)
					.collect(),
			)
		};
		// Even distinct expressions can evaluate to the same table key.
		let length = matches!(ty, Type::Array(_)).then_some(length);
		let mut result = Value::new(kind, ty, span).with(length, effects);
		result.origin = origin;
		Some(result)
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

	/// List literals, variadic calls and the console snapshot each spread
	/// before evaluating the next argument. The destination converts each item.
	pub(crate) fn spread_items(
		&mut self,
		body: &mut Body<'tree>,
		items: Vec<(bool, Value)>,
		ty: Type,
		span: SourceSpan,
		append: impl Fn(&mut Self, &mut Body<'tree>, Value, Value) -> Option<Value>,
	) -> Option<ExpressionKind> {
		let local = body.temporary(span, ty)?;
		let array = Value::new(ExpressionKind::Local(local), ty, span);
		let empty = Value::new(ExpressionKind::Array(Vec::new()), ty, span);
		let mut statements = vec![Statement::Declare {
			local,
			value: empty.expression,
		}];
		for (spread, value) in items {
			if !spread {
				let push = match ty {
					Type::Table(_) => crate::table_methods::table_put(array.clone(), value, span),
					_ => Change::Push.call(vec![array.clone(), value], Type::Void, span),
				};
				statements.push(Statement::Expression(push.expression));
			} else if self.types.collection_item(value.value_type()) == Some(Type::Never) {
				statements.push(Statement::Expression(value.expression));
			} else {
				let folded = append(self, body, value, array.clone())?;
				statements.push(Statement::Assign {
					local,
					path: Vec::new(),
					value: folded.expression,
				});
			}
		}
		Some(ExpressionKind::Sequence(Block {
			statements,
			result: Some(Box::new(array.expression)),
		}))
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
		let facts = crate::access::IndexFacts::selected(body, &index, array.side());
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
		let facts = crate::access::IndexFacts::selected(body, &index, array.side());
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
		let source = body.temporary(array.span(), array.value_type())?;
		let mut found = Value::new(
			ExpressionKind::Local(source),
			array.value_type(),
			array.span(),
		);
		found.interval = array.interval;
		found.origin = array.origin;
		Some((source, self.length(found, array.span())))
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
		let source = body.temporary(collection.span(), collection.value_type())?;
		let saved = Value::new(
			ExpressionKind::Local(source),
			collection.value_type(),
			collection.span(),
		);
		let position = self.traverse_collection(
			body,
			saved,
			crate::callbacks::Traversal::FindIndex,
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
		let facts = crate::access::IndexFacts::selected(body, &index, array.side());
		let (source, length) = self.found_length(body, &array)?;
		let offset = self.held(body, index, span, |checker, body, input| {
			let index = checker.local_value(body, input, span)?;
			let valid = bounds.test(checker, index.clone(), length.clone())?;
			let position = checker.normalized(length, index)?;
			let missing = Value::integer((-1).into(), integer, span);
			Some(match bounds.proof() {
				crate::facts::Proof::Always => position,
				crate::facts::Proof::Never => missing,
				crate::facts::Proof::Unknown => {
					Value::choice(valid, position, missing, integer, span)
				}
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

	fn index_facts(&mut self, facts: crate::access::IndexFacts) {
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
		let facts = crate::access::IndexFacts::at(index.side());
		let effects = self.effects.then(index.effects);
		let kind = ExpressionKind::Index {
			array: Box::new(self.expression),
			input,
			index: Box::new(crate::checked::Index {
				operand: index.expression,
				facts,
			}),
		};
		Self::new(kind, item, span).with(None, effects)
	}
}
