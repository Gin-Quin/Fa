//! Sets hold their keys. Map items are pairs, compared only by their first field.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	Expression, ExpressionKind, Index, IndexInput, ObjectPart, TableId, TableKind, TemplatePart,
	Type,
};
use crate::codes;
use crate::facts::{Condition, Origin, Side};
use crate::intervals::Interval;
use crate::scopes::Body;
use crate::values::{Value, Wants};

#[derive(Clone)]
pub struct MapTest {
	pub source: Origin,
	pub guard: Option<Side>,
	key: Expression,
}

impl TableKind {
	pub fn named(name: &str) -> Option<Self> {
		Some(match name {
			"Map" => Self::Map,
			"Set" => Self::Set,
			"GrowingMap" => Self::GrowingMap,
			"GrowingSet" => Self::GrowingSet,
			_ => return None,
		})
	}
}

impl Checker<'_> {
	pub fn table_type(
		&mut self,
		kind: TableKind,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Type> {
		let item = match (kind, arguments) {
			(TableKind::Set | TableKind::GrowingSet, [item]) => self.written_type(*item, false)?,
			(TableKind::Map | TableKind::GrowingMap, [_, _]) => self.tuple_type(arguments, span)?,
			_ => {
				let parameters = match kind {
					TableKind::Set | TableKind::GrowingSet => "Item",
					TableKind::Map | TableKind::GrowingMap => "Key, Value",
				};
				self.error(
					codes::UNKNOWN_TYPE,
					format!("Write the type parameters as `{kind:?}<{parameters}>`"),
					span,
				);
				return None;
			}
		};
		self.checked_table(item, kind, span)
	}

	pub fn checked_table(&mut self, item: Type, kind: TableKind, span: SourceSpan) -> Option<Type> {
		if matches!(kind, TableKind::Map | TableKind::GrowingMap)
			&& !matches!(item, Type::Object(id) if self.types.is_tuple(id) && self.types.fields(id).len() == 2)
		{
			self.error(
				codes::TYPE_MISMATCH,
				"A map needs a collection of (key, value) pairs",
				span,
			);
			return None;
		}
		let ty = self.types.table(item, kind);
		let Type::Table(id) = ty else { unreachable!() };
		let key = self.types.table_key(id);
		if self.lacks_equality(key) {
			self.error(
				codes::INCOMPARABLE_KEY,
				format!(
					"A key needs equality, and {} holds a function, a task, a subscription or a shared value",
					self.describe(key)
				),
				span,
			);
			return None;
		}
		if self.types.contains_type([key], Type::is_pool) {
			let message = "A pool has no order, so it can't be in a key";
			self.error(codes::INCOMPARABLE_KEY, message, span);
			return None;
		}
		Some(ty)
	}

	pub(crate) fn map_literal_keys<'a>(
		&mut self,
		body: &mut Body,
		entries: impl Iterator<Item = &'a Expression>,
		id: TableId,
	) -> Option<Origin> {
		let mut keys = Vec::new();
		for key in entries.filter_map(entry_key) {
			if keys.iter().any(|&previous| same_literal(previous, key)) {
				self.error(
					codes::DUPLICATE_KEY,
					"This key already has a value in the map literal",
					key.span,
				);
				return None;
			}
			keys.push(key);
		}
		let side = body.facts.new_value(Interval::of_type(Type::Table(id))?);

		for key in keys {
			if same_literal(key, key) {
				body.map_tests.push(MapTest {
					source: side.origin?,
					guard: None,
					key: key.clone(),
				});
			}
		}
		side.origin
	}

	pub fn table_membership(
		&mut self,
		body: &mut Body,
		table: Value,
		key: Value,
		key_first: bool,
		span: SourceSpan,
	) -> Option<Value> {
		if !key.effects.completes {
			return Some(key.after(table).at(span));
		}
		let guard = if let Type::Table(id) = table.value_type()
			&& id.is_map()
			&& let Some(source) = table.origin
			&& stable_key(body, &key.expression)
		{
			let guard = body.facts.new_value(Interval::of_type(Type::Boolean)?);
			body.map_tests.push(MapTest {
				source,
				guard: Some(guard),
				key: key.expression.clone(),
			});
			Some(Condition::holds(guard))
		} else {
			None
		};
		let index = self.key_index(table, key, key_first, span);
		let mut found = self.key_found(index, span)?;
		found.condition = guard;
		Some(found)
	}

	pub(crate) fn key_index(
		&self,
		table: Value,
		key: Value,
		key_first: bool,
		span: SourceSpan,
	) -> Value {
		let effects = if key_first {
			key.effects.then(table.effects)
		} else {
			table.effects.then(key.effects)
		};
		let kind = ExpressionKind::KeyIndex {
			table: Box::new(table.expression),
			key: Box::new(key.expression),
			key_first,
		};
		Value::new(kind, Type::Integer(self.integer()), span).with(None, effects)
	}
}

fn entry_key(entry: &Expression) -> Option<&Expression> {
	let ExpressionKind::Object(parts) = &entry.kind else {
		return None;
	};
	let ObjectPart::Value(0, key) = parts.first()? else {
		return None;
	};
	Some(key)
}

pub(crate) fn different_keys(left: &Expression, right: &Expression) -> bool {
	same_literal(left, left) && same_literal(right, right) && !same_literal(left, right)
}

pub(crate) fn same_literal(left: &Expression, right: &Expression) -> bool {
	use ExpressionKind::*;
	match (&left.kind, &right.kind) {
		(Integer(a), Integer(b)) => a == b,
		(BigInt(a), BigInt(b)) => a == b,
		(String(a), String(b)) => a == b,
		(Boolean(a), Boolean(b)) => a == b,
		(None, None) => true,
		(Float(a), Float(b)) => {
			let (a, b) = (f64::from_bits(*a), f64::from_bits(*b));
			a == b || a.is_nan() && b.is_nan()
		}
		(Object(first), Object(second)) => first.len() == second.len() && first.iter().all(|part| {
			let ObjectPart::Value(index, a) = part else { return false };
			second.iter().any(|field| matches!(field, ObjectPart::Value(position, b) if position == index && same_literal(a, b)))
		}),
		_ => false,
	}
}

fn stable_key(body: &Body, key: &Expression) -> bool {
	match key.kind {
		ExpressionKind::Local(local) => body
			.local(local)
			.is_some_and(|state| !state.kind.is_mutable() && state.item_of.is_none()),
		_ => same_literal(key, key),
	}
}

impl Body<'_> {
	fn has_key(&self, map: &Value, key: &Value) -> bool {
		self.map_tests.iter().rev().any(|test| {
			Some(test.source) == map.origin
				&& test.guard.is_none_or(|guard| self.facts.resolve(guard).interval.minimum == 1)
				&& (same_literal(&test.key, &key.expression)
					|| matches!((&test.key.kind, &key.expression.kind), (ExpressionKind::Local(first), ExpressionKind::Local(second)) if first == second))
		})
	}
}

impl<'tree> Checker<'tree> {
	/// The index belongs to the evaluated table. Keep the original place for
	/// writes through a value, while the key lookup reads the saved receiver.
	pub fn map_item(
		&mut self,
		body: &mut Body<'tree>,
		map: Value,
		id: TableId,
		index: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let (key_type, value_type) = self.types.map_pair(id)?;
		let key = self.value(body, index, Wants::Type(key_type))?;
		if !key.effects.completes {
			return Some(key.after(map).at(span));
		}
		let source = body.searched(&map)?;
		let saved = Value::new(ExpressionKind::Local(source), Type::Table(id), map.span());
		let identity = Index::keyed(&key);
		let position = if body.has_key(&map, &key) {
			self.key_index(saved, key, false, span)
		} else {
			self.checked_key(body, saved, key, span)?
		};
		let kind = ExpressionKind::Index {
			array: Box::new(map.expression),
			input: Some(IndexInput::MapSlot {
				table: source,
				key: identity,
				optional: false,
			}),
			index: Index::plain(position.expression),
		};
		let item = Value::new(kind, self.types.table_item(id), span)
			.with(None, map.effects.then(position.effects));
		Some(item.field(1, value_type))
	}

	fn checked_key(
		&mut self,
		body: &mut Body<'tree>,
		map: Value,
		key: Value,
		span: SourceSpan,
	) -> Option<Value> {
		self.held(body, key, span, |checker, body, local| {
			let key = checker.local_value(body, local, span)?;
			let position = checker.key_index(map, key.clone(), false, span);
			checker.held(body, position, span, |checker, body, local| {
				let position = checker.local_value(body, local, span)?;
				let present = checker.key_found(position.clone(), span)?;
				let text = ExpressionKind::Template(vec![TemplatePart::Expression(key.expression)]);
				let field = Value::new(text, Type::String, span);
				let failure =
					checker.operation_failure(body, "[]", "KeyNotFound", vec![field], span)?;
				Some(Value::choice(
					present,
					position,
					failure,
					Type::Integer(checker.integer()),
					span,
				))
			})
		})
	}
}
