//! A table mutator names its receiver as a place. Bind the path and each
//! argument before looking up a key, including an unused default value.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	Block, Builtin, Callee, ComparisonOperator, ExpressionKind, Integer, LocalId, ObjectPart,
	PathStep, Statement, TableId, TableKind, Type,
};
use crate::codes;
use crate::facts::Side;
use crate::field_facts::FieldChange;
use crate::intervals::Interval;
use crate::references::Change;
use crate::scopes::Body;
use crate::values::{Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	pub(crate) fn collection_write(
		&mut self,
		body: &mut Body,
		root: LocalId,
		path: &[PathStep],
		ty: Type,
		span: SourceSpan,
	) -> Option<()> {
		self.table_write(body, root, path, ty, span, Change::Replace)
	}

	pub(crate) fn table_write(
		&mut self,
		body: &mut Body,
		root: LocalId,
		path: &[PathStep],
		ty: Type,
		span: SourceSpan,
		change: Change,
	) -> Option<()> {
		self.check_change(body, root, path, span, change)?;
		self.change_fields(body, root, path, FieldChange::Contents, span);
		if let Some(slot) = self.length_slot(body, root, path, ty, span) {
			body.facts
				.assign(slot, Side::within(Interval::of_type(ty)?));
			self.sync_aliases(body, slot, None);
		}
		Some(())
	}

	fn table_parameters(
		&mut self,
		id: TableId,
		name: &str,
		span: SourceSpan,
	) -> Option<Vec<(&'static str, Type)>> {
		if matches!(id.kind, TableKind::GrowingMap | TableKind::GrowingSet)
			&& matches!(name, "delete" | "take" | "clear")
		{
			self.error(
				codes::GROWING_CHANGE,
				format!("A growing collection cannot remove entries with `{name}`"),
				span,
			);
			return None;
		}
		let key = self.types.table_key(id);
		Some(match name {
			"reserve" => {
				let mut size = self.integer();
				size.minimum = Integer::ZERO;
				vec![("additional", Type::Integer(size))]
			}
			"clear" => vec![],
			"getOrInsert" => vec![("key", key), ("value", self.types.map_pair(id)?.1)],
			_ => vec![(if id.is_map() { "key" } else { "item" }, key)],
		})
	}

	pub fn table_method(
		&mut self,
		body: &mut Body<'tree>,
		mut table: Value,
		(name, mark, by_ref): (&str, usize, bool),
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let ty = table.value_type();
		let Type::Table(id) = ty else {
			unreachable!("table method")
		};
		let parameters = self.table_parameters(id, name, span)?;
		let positions = self.positions(name, span, arguments, &parameters, |_| false)?;
		let mut prefix = Vec::new();
		let mut effects = table.effects;
		let by_ref = by_ref && matches!(name, "get" | "getOrInsert");
		let destination = if name == "get" && by_ref {
			None
		} else if name == "get" {
			let receiver = self.bind_argument(body, ty, table, &mut prefix)?;
			table = Value::new(ExpressionKind::Local(receiver), ty, span);
			None
		} else {
			if by_ref && crate::iteration::place_root(&table.expression).is_none() {
				self.error(
					codes::EXPECTED_PLACE,
					"Bind the table before borrowing its entry",
					table.span(),
				);
				return None;
			}
			let root = self.mutable_receiver(body, &mut table, name, &mut prefix)?;
			let path = if by_ref {
				let mut path = Vec::new();
				crate::iteration::place(&table.expression, Some(&mut path))?;
				path
			} else {
				self.writable_path(body, &mut table.expression, &mut prefix)?
			};
			Some((root, path))
		};
		let mut key = None;
		let mut values = vec![None; parameters.len()];
		for (position, index) in positions {
			let expected = parameters[position].1;
			let argument = self.value(body, index, Wants::Type(expected))?;
			if position == 0 {
				key = Some(Box::new(argument.expression.clone()));
			}
			if destination.is_some() {
				self.check_alias(body, &table.expression, &argument.expression, name)?;
			}
			effects = effects.then(argument.effects);
			if !effects.completes {
				prefix.push(Statement::Expression(argument.expression));
				return Some(Value::stopped(prefix, effects, span));
			}
			let local = self.bind_argument(body, expected, argument, &mut prefix)?;
			values[position] = Some(Value::new(ExpressionKind::Local(local), expected, span));
		}
		let mut values = values.into_iter().collect::<Option<Vec<_>>>()?;
		if let Some((root, path)) = destination {
			if body.invalidated(&self.types, mark, root, &path, true) {
				self.error(
					codes::CONFLICTING_CHANGE,
					"An argument changes the receiving table",
					span,
				);
				return None;
			}
			let change = match name {
				// A regular set can rehash on any structural operation.
				_ if id.kind == TableKind::Set => Change::Replace,
				"reserve" => Change::Capacity,
				"getOrInsert" | "add" => Change::RetainItems,
				"clear" => Change::Replace,
				_ => Change::Table {
					key: key.take()?,
					removed: true,
				},
			};
			if name == "reserve" {
				self.check_change(body, root, &path, span, change)?;
			} else {
				self.table_write(body, root, &path, ty, span, change)?;
			}
			if name == "clear" {
				prefix.push(Statement::Assign {
					local: root,
					path,
					value: Value::new(ExpressionKind::Array(Vec::new()), ty, span).expression,
				});
			}
			effects = effects.then(Effects::effect(false, true));
		}
		if by_ref {
			let source = body.temporary(table.span(), ty)?;
			let saved = Value::new(ExpressionKind::Local(source), ty, span);
			let mut position = self.entry_position(body, saved, values, span)?.into_block();
			position.block.statements.splice(..0, prefix);
			let index = position.into_value(span);
			let optional = name == "get";
			let input = Some(crate::checked::IndexInput::MapSlot {
				table: source,
				key: key?,
				optional,
			});
			let pair = table
				.indexed(input, index, self.types.table_item(id), span)
				.with(None, effects);
			let value = self.types.map_pair(id)?.1;
			return Some(pair.field(
				1,
				if optional {
					self.optional(value)
				} else {
					value
				},
			));
		}
		let result = match name {
			"reserve" | "clear" => None,
			"add" => Some(table_put(table, values.remove(0), span)),
			_ => Some(self.table_lookup(body, table, name, values, span)?),
		};
		let value_type = result.as_ref().map_or(Type::Void, Value::value_type);
		let block = Block {
			statements: prefix,
			result: result.map(|value| Box::new(value.expression)),
		};
		Some(Value::new(ExpressionKind::Sequence(block), value_type, span).with(None, effects))
	}

	/// A borrowed lookup returns the position of the original slot, including
	/// one just inserted. The key and eager default have already been bound.
	fn entry_position(
		&mut self,
		body: &mut Body<'tree>,
		table: Value,
		mut arguments: Vec<Value>,
		span: SourceSpan,
	) -> Option<Value> {
		let key = arguments.remove(0);
		let index = self.key_index(table.clone(), key.clone(), false, span);
		let Some(default) = arguments.pop() else {
			return Some(index);
		};
		self.held(body, index, span, |checker, body, local| {
			let index = checker.local_value(body, local, span)?;
			let found = checker.key_found(index.clone(), span)?;
			let insert = checker.map_put(table.clone(), key.clone(), default, span);
			let mut missing = checker.key_index(table, key, false, span).into_block();
			missing.prepend(Statement::Expression(insert.expression), insert.effects);
			Some(Value::choice(
				found,
				index,
				missing.into_value(span),
				Type::Integer(checker.integer()),
				span,
			))
		})
	}

	fn table_lookup(
		&mut self,
		body: &mut Body<'tree>,
		table: Value,
		name: &str,
		mut arguments: Vec<Value>,
		span: SourceSpan,
	) -> Option<Value> {
		let Type::Table(id) = table.value_type() else {
			unreachable!("table method")
		};
		let key = arguments.remove(0);
		let index = self.key_index(table.clone(), key.clone(), false, span);
		self.held(body, index, span, |checker, body, local| {
			let index = checker.local_value(body, local, span)?;
			let found = checker.key_found(index.clone(), span)?;
			let item = checker.types.table_item(id);
			let entry = if matches!(name, "take" | "delete") {
				let call = ExpressionKind::Call {
					callee: Callee::Builtin(Builtin::TableTake),
					arguments: vec![table.expression.clone(), index.expression],
				};
				Value::new(call, item, span)
			} else {
				Value::array_read(table.clone(), None, index, item, span)
			};
			if name == "delete" {
				let mut removed = Value::boolean(true, span).into_block();
				removed.prepend(Statement::Expression(entry.expression), Effects::NONE);
				return Some(Value::choice(
					found,
					removed.into_value(span),
					Value::boolean(false, span),
					Type::Boolean,
					span,
				));
			}
			let present = match checker.types.map_pair(id) {
				Some((_, value)) => entry.field(1, value),
				None => entry,
			};
			let (missing, result) = if let Some(default) = arguments.pop() {
				let insert = checker.map_put(table, key, default.clone(), span);
				let mut missing = default.into_block();
				missing.prepend(Statement::Expression(insert.expression), insert.effects);
				(missing.into_value(span), present.value_type())
			} else {
				(
					Value::new(ExpressionKind::None, Type::None, span),
					checker.optional(present.value_type()),
				)
			};
			Some(Value::choice(found, present, missing, result, span))
		})
	}

	pub fn key_found(&mut self, index: Value, span: SourceSpan) -> Option<Value> {
		let zero = Value::integer(Integer::ZERO, Type::Integer(self.integer()), span);
		self.compared(
			vec![index, zero],
			&[ComparisonOperator::GreaterOrEqual],
			span,
		)
	}

	pub fn map_put(&self, map: Value, key: Value, value: Value, span: SourceSpan) -> Value {
		let Type::Table(id) = map.value_type() else {
			unreachable!("map write")
		};
		if !key.effects.completes {
			return key.at(span);
		}
		if !value.effects.completes {
			return value.after(key).at(span);
		}
		let pair = ExpressionKind::Object(vec![
			ObjectPart::Value(0, key.expression),
			ObjectPart::Value(1, value.expression),
		]);
		let entry = Value::new(pair, self.types.table_item(id), span)
			.with(None, key.effects.then(value.effects));
		table_put(map, entry, span)
	}
}

pub(crate) fn table_put(table: Value, item: Value, span: SourceSpan) -> Value {
	let effects = table
		.effects
		.then(item.effects)
		.then(Effects::effect(false, true));
	let call = ExpressionKind::Call {
		callee: Callee::Builtin(Builtin::TablePut),
		arguments: vec![table.expression, item.expression],
	};
	Value::new(call, Type::Boolean, span).with(None, effects)
}

impl<'tree> Checker<'tree> {
	pub fn map_column(
		&mut self,
		body: &mut Body<'tree>,
		table: Value,
		id: TableId,
		name: &str,
		span: SourceSpan,
	) -> Option<Value> {
		let (key, value) = self.types.map_pair(id)?;
		let (position, ty) = if name == "keys" { (0, key) } else { (1, value) };
		let target = self.types.array(ty);
		let empty = Value::new(ExpressionKind::Array(Vec::new()), target, span);
		let table = table.giving_items(&self.types, ty);
		self.fold_collection(body, table, empty, |checker, _, _, output, item, _| {
			let field = item.field(position, ty).stored_item(&checker.types);
			let push =
				crate::array_methods::Change::Push.call(vec![output, field], Type::Void, span);
			Some(push.into_block().block)
		})
	}

	pub fn set_operation(
		&mut self,
		body: &mut Body<'tree>,
		first: Value,
		name: &str,
		other: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let ty = first.value_type();
		let second = self.value(body, other, Wants::Type(ty))?;
		if !second.effects.completes {
			return Some(second.after(first).at(span));
		}
		let effects = first.effects.then(second.effects);
		let mut result = self.capture(
			body,
			first,
			span,
			second.effects.has_effect,
			|checker, body, left| {
				let first = Value::new(ExpressionKind::Local(left), ty, span);
				checker.held(body, second, span, |checker, body, right| {
					let second = Value::new(ExpressionKind::Local(right), ty, span);
					checker.combine_sets(body, first, second, name, span)
				})
			},
		)?;
		result.effects = effects;
		Some(result)
	}

	fn combine_sets(
		&mut self,
		body: &mut Body<'tree>,
		first: Value,
		second: Value,
		name: &str,
		span: SourceSpan,
	) -> Option<Value> {
		let item = self.types.collection_item(first.value_type())?;
		let result = self.types.table(item, TableKind::Set);
		if name == "union" {
			let initial = if first.value_type() == result {
				first.stored_collection(&self.types)
			} else {
				self.collect_items(body, first, result)?
			};
			return self.append_items(body, second, initial);
		}
		let first = if name == "isSubsetOf" {
			first
		} else {
			first.giving_items(&self.types, item)
		};
		let initial = if name == "isSubsetOf" {
			Value::boolean(true, span)
		} else {
			Value::new(ExpressionKind::Array(Vec::new()), result, span)
		};
		self.fold_collection(
			body,
			first,
			initial,
			|checker, _, local, output, item, _| {
				let position = checker.key_index(second, item.clone(), false, span);
				let found = checker.key_found(position, span)?;
				let include = if name == "intersection" {
					found
				} else {
					Self::negation(found)
				};
				let statement = if name == "isSubsetOf" {
					Statement::Assign {
						local,
						path: Vec::new(),
						value: Value::boolean(false, span).expression,
					}
				} else {
					Statement::Expression(
						table_put(output, item.stored_item(&checker.types), span).expression,
					)
				};
				let branch = ExpressionKind::If {
					condition: Box::new(include.expression),
					then_block: Block {
						statements: vec![statement],
						result: None,
					},
					else_block: None,
				};
				Some(Value::new(branch, Type::Void, span).into_block().block)
			},
		)
	}
}
