//! Sets hold their keys. Map items are pairs, compared only by their first field.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	ComparisonOperator, Expression, ExpressionKind, Integer, ObjectPart, TableId, TableKind, Type,
};
use crate::codes;
use crate::values::Value;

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
		Some(self.types.table(item, kind))
	}

	pub fn table_literal(&mut self, mut value: Value, id: TableId) -> Option<Value> {
		if !value.effects.completes {
			return Some(value);
		}
		let ExpressionKind::Array(entries) = &value.expression.kind else {
			unreachable!("list literal")
		};
		if id.is_map() {
			let mut keys = Vec::new();
			for key in entries.iter().filter_map(entry_key) {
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
		}
		value.expression.value_type = Type::Table(id);
		// Different expressions can evaluate to the same key.
		value.interval = None;
		Some(value)
	}

	pub fn table_membership(
		&mut self,
		table: Value,
		key: Value,
		key_first: bool,
		span: SourceSpan,
	) -> Option<Value> {
		if !key.effects.completes {
			return Some(key.after(table).at(span));
		}
		let index = self.key_index(table, key, key_first, span);
		let zero = Value::integer(Integer::ZERO, Type::Integer(self.integer()), span);
		self.compared(
			vec![index, zero],
			&[ComparisonOperator::GreaterOrEqual],
			span,
		)
	}

	fn key_index(&self, table: Value, key: Value, key_first: bool, span: SourceSpan) -> Value {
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

fn same_literal(left: &Expression, right: &Expression) -> bool {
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
