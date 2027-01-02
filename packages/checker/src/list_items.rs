//! The items of a list literal: values, spreads, and those that an `if`, a `for` or a `when`
//! adds (design/checker.md, section 5.24).

use fa_parser::SourceSpan;

use crate::additions::change;
use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, ArrayStorage, Block, Builtin, Category, Expression, ExpressionKind,
	Integer, ListItem, LocalId, Range, Statement, TableKind, TemplatePart, Type,
};
use crate::codes;
use crate::intervals::{Interval, arithmetic};
use crate::iteration::Count;
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::{Effects, Value, Wants, Way};

#[derive(Clone, Copy)]
pub enum ListItems<'items> {
	/// Between the brackets of a literal, where an `if` and a `for` can add items.
	Written(&'items [usize]),
	/// The arguments that a variadic parameter gathers.
	Arguments(&'items [usize]),
}

/// What a list literal knows of its items while it is checked.
#[derive(Clone)]
pub struct List {
	expected: Option<Type>,
	joined: Option<Way>,
	/// Whether every task that the items hold is fresh.
	is_fresh: bool,
	rounds: Vec<Rounds>,
}

/// The rounds of a `for` that adds items.
#[derive(Clone)]
struct Rounds {
	counter: LocalId,
	count: Interval,
	/// What tells the elements of a round apart from those of the others, on a display.
	key: Option<Expression>,
}

/// Where the items of a checked literal go.
struct Destination<'list, Append> {
	/// Nothing when the code before the last item never completes.
	collection: Option<Value>,
	/// The type that the items joined, when the place of the literal gives none.
	joined: Option<Type>,
	rounds: &'list [Rounds],
	append: Append,
}

impl<'tree> Checker<'tree> {
	/// Say how many times the `for` of a list literal adds its items, before its first round.
	pub(crate) fn count_rounds(&mut self, body: &mut Body<'tree>, count: &Count) {
		let key = self.round_key(count);
		let counter = &count.counter;
		let start = body.facts.read(counter.local).map(|start| start.interval);
		let mut rounds = match (&*counter.range, start, counter.end) {
			(Range::Direct { inclusive, .. }, Some(start), Some(end)) => {
				arithmetic(ArithmeticOperator::Subtract, end.interval, start)
					.plus(i128::from(*inclusive))
			}
			_ => Interval::lengths(),
		};
		if counter.code_point.is_some() || count.may_skip() {
			rounds.minimum = 0.into();
		}
		if let Some(list) = &mut body.list {
			list.rounds.push(Rounds {
				counter: counter.local,
				count: rounds.within_lengths(),
				key,
			});
		}
	}

	/// The way the collection identifies its items: the key of a map, the value of a set, the
	/// position in an array, the slot of a pool and the items that left it. An element has a key of
	/// its own.
	fn round_key(&mut self, count: &Count) -> Option<Expression> {
		self.components.display?;
		let position = Value::new(
			ExpressionKind::Local(count.counter.local),
			Type::Integer(self.integer()),
			count.counter.range.span(),
		);
		let (item, span) = (count.item.as_ref(), position.span());
		let site = format!("{:x}:", self.generated_identity());
		let mut parts = vec![TemplatePart::Text(site)];
		let key = item.and_then(|item| self.item_key(item));
		if key.is_none()
			&& let Some(ExpressionKind::Index { array: pool, .. }) =
				item.map(|item| &item.expression.kind)
			&& pool.value_type.is_pool()
		{
			let departures = ExpressionKind::Departures {
				pool: pool.clone(),
				slot: Box::new(position.expression.clone()),
			};
			let departures = Value::new(departures, position.value_type(), span);
			parts.extend([
				TemplatePart::Expression(departures.expression),
				TemplatePart::Text(".".into()),
			]);
		}
		parts.extend([
			TemplatePart::Expression(key.unwrap_or(position).expression),
			TemplatePart::Text("/".into()),
		]);
		let text = ExpressionKind::Template(parts);
		Some(Value::new(text, Type::String, span).expression)
	}

	fn item_key(&mut self, item: &Value) -> Option<Value> {
		let ExpressionKind::Index { array, .. } = &item.expression.kind else {
			return None;
		};
		let mut key = match (array.value_type, item.value_type()) {
			(Type::Table(id), _) if !id.is_map() => item.clone(),
			(Type::Table(_), Type::Object(pair)) => {
				self.field_at(item.clone(), pair, 0, item.span())
			}
			(_, Type::Object(element)) if self.types.is_element(item.value_type()) => {
				return self.element_key_of(item.clone(), element);
			}
			_ => return None,
		};
		if key.value_type().is_number() {
			return Some(key);
		}
		// Inside an array the text has quotes: `"1"` is not `1`, and nothing in it ends the key.
		let (ty, span) = (self.types.array(key.value_type()), key.span());
		key.expression.wrap(ExpressionKind::Copy);
		Some(Value::new(
			ExpressionKind::Array(vec![key.expression]),
			ty,
			span,
		))
	}
}

impl Interval {
	/// No list has fewer items or more, whatever the numbers that its code multiplies.
	pub(crate) fn within_lengths(self) -> Self {
		let all = Interval::lengths();
		let bound = |number: Integer| number.max(all.minimum).min(all.maximum);
		Interval {
			minimum: bound(self.minimum),
			maximum: bound(self.maximum),
		}
	}
}

impl<'tree> Checker<'tree> {
	pub(crate) fn list_literal(
		&mut self,
		body: &mut Body<'tree>,
		items: ListItems,
		span: SourceSpan,
		target: Option<Type>,
		infer: Option<TableKind>,
	) -> Option<Value> {
		let expected = target.and_then(|ty| self.types.collection_item(ty));
		let list = List {
			expected,
			joined: None,
			is_fresh: true,
			rounds: Vec::new(),
		};
		let outer = body.list.replace(Box::new(list));
		let checked = self.checked_items(body, items);
		let list = std::mem::replace(&mut body.list, outer)?;
		let (items, effects) = checked?;
		if !effects.completes {
			let mut block = Block {
				statements: items.into_iter().map(Statement::Expression).collect(),
				result: None,
			};
			let nowhere = Destination {
				collection: None,
				joined: None,
				rounds: &[],
				append: Self::place_spread,
			};
			self.place_items(body, &mut block, &nowhere)?;
			return Some(Value::stopped(block.statements, effects, span));
		}
		let item = expected
			.or_else(|| list.joined?.value_type)
			.unwrap_or(Type::Never);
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
			let entries = items.iter().filter_map(single_value);
			Some(self.map_literal_keys(body, entries, id)?)
		} else {
			None
		};
		let joined = expected.is_none().then_some(item);
		let (kind, length) = if items.iter().all(|item| single_value(item).is_some()) {
			let length = Interval::exact(items.len() as i128);
			let values = items.into_iter().map(|item| {
				let ExpressionKind::Item(item) = item.kind else {
					unreachable!("every item is a single value")
				};
				self.placed_value(body, item.value, joined)
			});
			(
				ExpressionKind::Array(values.collect::<Option<_>>()?),
				length,
			)
		} else {
			let destination = Destination {
				collection: None,
				joined,
				rounds: &list.rounds,
				append: Self::place_spread,
			};
			let (gathered, length) = self.gathered_items(body, items, ty, span, destination)?;
			if let Some(result) = &gathered.result
				&& let ExpressionKind::Local(local) = result.kind
			{
				body.facts.set_fresh(local, list.is_fresh);
			}
			(ExpressionKind::Sequence(gathered), length)
		};
		if let Type::Array(id) = ty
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
		// Even distinct expressions can evaluate to the same table key.
		let length = matches!(ty, Type::Array(_)).then_some(length);
		let mut result = Value::new(kind, ty, span).with(length, effects);
		result.origin = origin;
		Some(result)
	}

	/// The items as far as the code completes, each one an `Item` or the code that adds some.
	fn checked_items(
		&mut self,
		body: &mut Body<'tree>,
		items: ListItems,
	) -> Option<(Vec<Expression>, Effects)> {
		let (items, chooses) = match items {
			ListItems::Written(items) => (items, true),
			ListItems::Arguments(items) => (items, false),
		};
		let mut checked = Vec::with_capacity(items.len());
		let mut effects = Effects::NONE;
		for &index in items {
			let item = if chooses && syntax::chooses_items(self.tree, index) {
				self.value(body, index, Wants::Item)?
			} else {
				self.list_item(body, index)?
			};
			effects = effects.then(item.effects);
			checked.push(item.expression);
			if !effects.completes {
				break;
			}
		}
		Some((checked, effects))
	}

	/// One value of the list literal around this code, or a spread.
	pub(crate) fn list_item(&mut self, body: &mut Body<'tree>, index: usize) -> Option<Value> {
		let expected = body.list.as_ref()?.expected;
		let spread = syntax::spread(self.tree, index);
		let wants = match (spread, expected) {
			(None, Some(ty)) => Wants::Type(ty),
			(Some(source), Some(ty))
				if matches!(syntax::view(self.tree, source), View::List(_)) =>
			{
				Wants::Type(self.types.array(ty))
			}
			_ => Wants::Value,
		};
		let source = spread.unwrap_or(index);
		let mut value = self.value(body, source, wants)?;
		if self.components.display.is_some() && is_name(syntax::view(self.tree, source)) {
			value = self.placed_elements(body, value)?;
		}
		if !value.effects.completes {
			return Some(value);
		}
		let (way, length) = if spread.is_some() {
			let ty = self.spread_type(&value)?;
			let way = Way {
				value_type: (ty != Type::Never).then_some(ty),
				is_literal: false,
				interval: Interval::of_type(ty),
				span: value.span(),
			};
			(way, value.side().interval)
		} else {
			if value.value_type() == Type::Void {
				self.no_item(value.span());
				return None;
			}
			(Way::of_value(&value), Interval::exact(1))
		};
		if !self.is_fresh(body, &value.expression) {
			body.list.as_mut()?.is_fresh = false;
		}
		if expected.is_none() && way.value_type.is_some() {
			let joined = match body.list.as_ref()?.joined {
				None => way,
				Some(previous) => self.join(previous, way, Wants::Value)?,
			};
			body.list.as_mut()?.joined = Some(joined);
		}
		let (span, effects) = (value.span(), value.effects);
		let item = ExpressionKind::Item(Box::new(ListItem {
			value: value.expression,
			is_spread: spread.is_some(),
			length,
		}));
		Some(Value::new(item, Type::Void, span).with(None, effects))
	}

	fn no_item(&mut self, span: SourceSpan) {
		self.error(
			codes::VOID_VALUE,
			"This code gives no value for the item of the list",
			span,
		);
	}

	/// The block of an `if`, a `for` or a `when` ends with the item that it adds.
	pub(crate) fn gives_item(&mut self, statements: &[usize], block: SourceSpan) -> Option<()> {
		let last = statements.last();
		if last.is_some_and(|&last| syntax::gives_item(self.tree, last)) {
			return Some(());
		}
		self.no_item(last.map_or(block, |&last| self.span(last)));
		None
	}

	/// Lists and the console take each spread before the next argument runs.
	pub(crate) fn spread_items(
		&mut self,
		body: &mut Body<'tree>,
		items: Vec<(bool, Value)>,
		ty: Type,
		span: SourceSpan,
		append: impl Fn(&mut Self, &mut Body<'tree>, Value, Value) -> Option<Statement>,
	) -> Option<ExpressionKind> {
		let items = items.into_iter().map(|(is_spread, value)| {
			let span = value.span();
			let item = ListItem {
				length: value.side().interval,
				value: value.expression,
				is_spread,
			};
			Value::new(ExpressionKind::Item(Box::new(item)), Type::Void, span).expression
		});
		let destination = Destination {
			collection: None,
			joined: None,
			rounds: &[],
			append,
		};
		self.gathered_items(body, items.collect(), ty, span, destination)
			.map(|(block, _)| ExpressionKind::Sequence(block))
	}

	/// A list that the code of its items fills, and the bounds of its length.
	fn gathered_items<Append>(
		&mut self,
		body: &mut Body<'tree>,
		items: Vec<Expression>,
		ty: Type,
		span: SourceSpan,
		mut destination: Destination<Append>,
	) -> Option<(Block, Interval)>
	where
		Append: Fn(&mut Self, &mut Body<'tree>, Value, Value) -> Option<Statement>,
	{
		let local = body.temporary(span, ty)?;
		let list = Value::new(ExpressionKind::Local(local), ty, span);
		let mut block = Block {
			statements: items.into_iter().map(Statement::Expression).collect(),
			result: None,
		};
		destination.collection = Some(list.clone());
		let length = self.place_items(body, &mut block, &destination)?;
		let empty = Value::new(ExpressionKind::Array(Vec::new()), ty, span);
		let declaration = Statement::Declare {
			local,
			value: empty.expression,
		};
		block.statements.insert(0, declaration);
		block.result = Some(Box::new(list.expression));
		Some((block, length))
	}

	/// In an inferred join the type of the list was unknown while the item was checked.
	fn placed_value(
		&mut self,
		body: &mut Body<'tree>,
		value: Expression,
		joined: Option<Type>,
	) -> Option<Expression> {
		match joined {
			Some(item) => self.joined_record(body, value, item),
			None => Some(value),
		}
	}

	/// Replace each `Item` of the block by the code that adds it. Give the bounds of what a run of
	/// the block adds.
	fn place_items<Append>(
		&mut self,
		body: &mut Body<'tree>,
		block: &mut Block,
		destination: &Destination<Append>,
	) -> Option<Interval>
	where
		Append: Fn(&mut Self, &mut Body<'tree>, Value, Value) -> Option<Statement>,
	{
		let mut length = Interval::exact(0);
		for statement in &mut block.statements {
			let added = match statement {
				Statement::For {
					local, body: round, ..
				} => {
					let mut rounds = destination.rounds.iter().rev();
					let rounds = rounds.find(|rounds| rounds.counter == *local);
					if let Some(key) = rounds.and_then(|rounds| rounds.key.as_ref()) {
						self.key_items(body, round, key)?;
					}
					let added = self.place_items(body, round, destination)?;
					match rounds {
						Some(rounds) => {
							arithmetic(ArithmeticOperator::Multiply, added, rounds.count)
						}
						None => added,
					}
				}
				Statement::Expression(expression) => match &mut expression.kind {
					ExpressionKind::Item(_) => {
						let ExpressionKind::Item(item) =
							std::mem::replace(&mut expression.kind, ExpressionKind::None)
						else {
							unreachable!()
						};
						let length = item.length;
						*statement = self.placed_item(body, *item, destination)?;
						length
					}
					ExpressionKind::If {
						then_block,
						else_block,
						..
					} => {
						let added = self.place_items(body, then_block, destination)?;
						added.hull(match else_block {
							Some(other) => self.place_items(body, other, destination)?,
							None => Interval::exact(0),
						})
					}
					ExpressionKind::Do(block) | ExpressionKind::Sequence(block) => {
						self.place_items(body, block, destination)?
					}
					_ => continue,
				},
				_ => continue,
			};
			length = arithmetic(ArithmeticOperator::Add, length, added).within_lengths();
		}
		Some(length)
	}

	/// Adds the key of the round to those of the elements that the block gives to the list.
	fn key_items(
		&mut self,
		body: &mut Body<'tree>,
		block: &mut Block,
		key: &Expression,
	) -> Option<()> {
		for statement in &mut block.statements {
			match statement {
				Statement::For { body: round, .. } => self.key_items(body, round, key)?,
				Statement::Expression(expression) => match &mut expression.kind {
					ExpressionKind::Item(item) => match item.is_spread {
						true => self.key_elements(body, &mut item.value, key)?,
						false => self.key_element(body, &mut item.value, key)?,
					},
					ExpressionKind::If {
						then_block,
						else_block,
						..
					} => {
						self.key_items(body, then_block, key)?;
						if let Some(other) = else_block {
							self.key_items(body, other, key)?;
						}
					}
					ExpressionKind::Do(block) | ExpressionKind::Sequence(block) => {
						self.key_items(body, block, key)?;
					}
					_ => {}
				},
				_ => {}
			}
		}
		Some(())
	}

	fn placed_item<Append>(
		&mut self,
		body: &mut Body<'tree>,
		item: ListItem,
		destination: &Destination<Append>,
	) -> Option<Statement>
	where
		Append: Fn(&mut Self, &mut Body<'tree>, Value, Value) -> Option<Statement>,
	{
		let span = item.value.span;
		let Some(collection) = destination.collection.clone() else {
			return Some(Statement::Expression(item.value));
		};
		let ty = item.value.value_type;
		if item.is_spread {
			if self.types.collection_item(ty) == Some(Type::Never) {
				return Some(Statement::Expression(item.value));
			}
			let source =
				Value::new(item.value.kind, ty, span).with(Some(item.length), Effects::NONE);
			return (destination.append)(self, body, source, collection);
		}
		let value = self.placed_value(body, item.value, destination.joined)?;
		let value = Value::new(value.kind, value.value_type, span);
		let list = collection.span();
		let push = self.put_item(collection, value, list);
		Some(Statement::Expression(push.expression))
	}
}

impl<'tree> Checker<'tree> {
	/// Adds the items of a collection to the list, in one operation when they keep their form.
	fn place_spread(
		&mut self,
		body: &mut Body<'tree>,
		source: Value,
		list: Value,
	) -> Option<Statement> {
		let given = self.types.collection_item(source.value_type())?;
		let item = self.types.collection_item(list.value_type())?;
		if matches!(list.value_type(), Type::Array(id) if !id.is_bytes())
			&& self.keeps_form(given, item)
		{
			// Like the item of a literal, a unique one never leaves its collection.
			let is_unique = self.types.ownership(item) == Category::Unique;
			let source = match is_unique {
				true => source.copy_source().0.copied(),
				false => source,
			};
			return Some(change(Builtin::ArrayAppend, &list, source));
		}
		let filled = list.expression.clone();
		let folded = self.append_items(body, source, list)?;
		Some(assigned_list(&filled, folded))
	}
}

/// Gives the list the value that holds its items and those of a spread.
pub(crate) fn assigned_list(list: &Expression, value: Value) -> Statement {
	let ExpressionKind::Local(local) = list.kind else {
		unreachable!("a list is filled in a local")
	};
	Statement::Assign {
		local,
		path: Vec::new(),
		value: value.expression,
	}
}

/// The code of the value is not here: a call gives elements of its own.
fn is_name(source: View) -> bool {
	matches!(
		source,
		View::Name(_) | View::Access(_) | View::Index { .. } | View::SafeAccess { .. }
	)
}

fn single_value(item: &Expression) -> Option<&Expression> {
	match &item.kind {
		ExpressionKind::Item(item) if !item.is_spread => Some(&item.value),
		_ => None,
	}
}
