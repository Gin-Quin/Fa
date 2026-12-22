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
use crate::iteration::place_root;
use crate::scopes::{Body, LocalKind};
use crate::syntax::later;
use crate::values::{Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	pub(crate) fn table_write(
		&mut self,
		body: &mut Body,
		root: LocalId,
		path: &[PathStep],
		ty: Type,
		span: SourceSpan,
	) -> Option<()> {
		self.check_write(body, root, path, span)?;
		self.change_fields(body, root, path, FieldChange::Contents, span);
		if let Some(slot) = self.length_slot(body, root, path, ty, span) {
			body.facts
				.assign(slot, Side::within(Interval::of_type(ty)?));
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
			&& matches!(name, "delete" | "take" | "deleteWhere" | "clear")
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
			"deleteWhere" => {
				self.later(later("a collection callback", 2), span);
				return None;
			}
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
		(name, mark): (&str, usize),
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let ty = table.value_type();
		let Type::Table(id) = ty else {
			unreachable!("table method")
		};
		let parameters = self.table_parameters(id, name, span)?;
		self.argument_count(
			name,
			span,
			arguments,
			parameters.iter().map(|(name, _)| *name),
		)?;
		let mut prefix = Vec::new();
		let mut effects = table.effects;
		let destination = if name == "get" {
			let receiver = self.bind_argument(body, ty, table, &mut prefix)?;
			table = Value::new(ExpressionKind::Local(receiver), ty, span);
			None
		} else {
			let Some(root) = place_root(&table.expression).filter(|local| {
				body.local(*local)
					.is_some_and(|state| state.kind == LocalKind::Mutable)
			}) else {
				self.error(
					codes::MUTABLE_RECEIVER,
					format!("`{name}` needs a mutable receiver"),
					table.span(),
				);
				return None;
			};
			let path = self.writable_path(body, &mut table.expression, &mut prefix)?;
			Some((root, path))
		};
		let mut values = Vec::new();
		for (&index, (_, expected)) in arguments.iter().zip(parameters) {
			let argument = self.value(body, index, Wants::Type(expected))?;
			if destination.is_some() {
				self.check_alias(body, &table.expression, &argument.expression, name)?;
			}
			effects = effects.then(argument.effects);
			if !effects.completes {
				prefix.push(Statement::Expression(argument.expression));
				return Some(Value::stopped(prefix, effects, span));
			}
			let local = self.bind_argument(body, expected, argument, &mut prefix)?;
			values.push(Value::new(ExpressionKind::Local(local), expected, span));
		}
		if let Some((root, path)) = destination {
			if body.invalidated(mark, root, &path, true) {
				self.error(
					codes::CONFLICTING_CHANGE,
					"An argument changes the receiving table",
					span,
				);
				return None;
			}
			if name == "reserve" {
				self.check_write(body, root, &path, span)?;
			} else {
				self.table_write(body, root, &path, ty, span)?;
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
		Some(Value::new(ExpressionKind::Do(block), value_type, span).with(None, effects))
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
		self.fold_collection(body, table, empty, |_, _, _, output, item, _| {
			let field = item.field(position, ty);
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
		if name == "union" {
			return self.fold_collection(body, second, first, |_, _, _, result, item, _| {
				let insert = table_put(result, item, span);
				Some(Block {
					statements: vec![Statement::Expression(insert.expression)],
					result: None,
				})
			});
		}
		let initial = if name == "isSubsetOf" {
			Value::boolean(true, span)
		} else {
			Value::new(ExpressionKind::Array(Vec::new()), first.value_type(), span)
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
					Statement::Expression(table_put(output, item, span).expression)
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
