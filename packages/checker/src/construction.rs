//! Copying a collection or string evaluates the source before the storage hint.
//! The active engines ignore the hint but still run its effects and propagate errors.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{
	ArrayStorage, Block, ExpressionKind, Integer, Kind, Statement, TableKind, Type,
};
use crate::codes;
use crate::list_items::ListItems;
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::{Value, Wants};

pub enum Constructor {
	Array(ArrayStorage, Option<usize>),
	Table(TableKind, Option<usize>),
	Bytes,
	FilledBytes,
	FromUtf8 { lossy: bool },
	String,
}

impl<'tree> Checker<'tree> {
	pub fn collection_constructor(&self, body: &Body, callee: usize) -> Option<Constructor> {
		let View::Access([receiver, member]) = syntax::view(self.tree, callee) else {
			return None;
		};
		let View::Name(method) = syntax::view(self.tree, *member) else {
			return None;
		};
		let method = self.text(method);
		let (name, written) = match syntax::generic_type(self.tree, *receiver) {
			Some((name, _)) => (name, Some(*receiver)),
			None => {
				let View::Name(name) = syntax::view(self.tree, *receiver) else {
					return None;
				};
				(name, None)
			}
		};
		let name = self.text(name);
		if !self.sees_prelude(body, name) {
			return None;
		}
		match (name, method) {
			(name, "from") if let Some(kind) = TableKind::named(name) => {
				Some(Constructor::Table(kind, written))
			}
			(name, "from") if let Some(storage) = ArrayStorage::named(name) => {
				Some(Constructor::Array(storage, written))
			}
			("String", "from") if written.is_none() => Some(Constructor::String),
			("String", "fromUtf8" | "fromUtf8Lossy") if written.is_none() => {
				Some(Constructor::FromUtf8 {
					lossy: method == "fromUtf8Lossy",
				})
			}
			("Bytes", "from") if written.is_none() => Some(Constructor::Bytes),
			("Bytes", "filled") if written.is_none() => Some(Constructor::FilledBytes),
			_ => None,
		}
	}

	/// A positional source and the single named option `capacity`.
	fn construction_arguments(
		&mut self,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<(usize, Option<usize>)> {
		let mut source = None;
		let mut capacity = None;
		for &index in arguments {
			if let Some((name, value)) = syntax::supplied_argument(self.tree, index) {
				if self.text(name) != "capacity" {
					self.error(
						codes::UNKNOWN_ARGUMENT,
						"The only option of `from` is `capacity`",
						name.span(),
					);
					return None;
				}
				if capacity.replace(value).is_some() {
					self.error(
						codes::ARGUMENT_GIVEN_TWICE,
						"The capacity is already given",
						name.span(),
					);
					return None;
				}
			} else if source.is_some() || capacity.is_some() {
				self.error(
					codes::TOO_MANY_ARGUMENTS,
					"`from` takes one source and an optional `capacity = n`",
					self.span(index),
				);
				return None;
			} else {
				source = Some(index);
			}
		}
		let Some(source) = source else {
			self.error(
				codes::MISSING_ARGUMENT,
				"Give `from` a source to copy",
				span,
			);
			return None;
		};
		Some((source, capacity))
	}

	pub fn construct_collection(
		&mut self,
		body: &mut Body<'tree>,
		constructor: Constructor,
		arguments: &[usize],
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let ((source, result), capacity) = match constructor {
			Constructor::FromUtf8 { lossy } => {
				return self.decode_utf8(body, arguments, lossy, span);
			}
			Constructor::Bytes => return self.bytes_from(body, arguments, span),
			Constructor::FilledBytes => return self.filled_bytes(body, arguments, span),
			Constructor::String => {
				let (index, capacity) = self.construction_arguments(arguments, span)?;
				(
					(
						self.value(body, index, Wants::Type(Type::String))?,
						Type::String,
					),
					capacity,
				)
			}
			Constructor::Table(kind, written) => {
				let (index, capacity) = self.construction_arguments(arguments, span)?;
				let category = match kind {
					TableKind::Set | TableKind::GrowingSet => Kind::Set,
					TableKind::Map | TableKind::GrowingMap => Kind::Map,
				};
				let expected = match (written, self.wanted(wants, category)) {
					(Some(ty), _) => Some(self.written_in(body, ty, false)?),
					(None, Wants::Type(Type::Table(id)))
						if id.kind == kind
							&& matches!(syntax::view(self.tree, index), View::List(_)) =>
					{
						if capacity.is_none()
							&& !matches!(wants.value(), Wants::Type(Type::Union(_)))
						{
							self.warning(
								codes::NEEDLESS_FROM,
								"The collection type is already known here. Write the list literal directly",
								span,
							);
						}
						Some(Type::Table(id))
					}
					_ => None,
				};
				let source = self.table_source(body, index, kind, expected)?;
				let ty = source.value_type();
				((source, ty), capacity)
			}
			Constructor::Array(storage, written) => {
				let (index, capacity) = self.construction_arguments(arguments, span)?;
				let literal = matches!(syntax::view(self.tree, index), View::List(_));
				let expected = match (written, wants.value()) {
					(Some(ty), _) => Some(self.written_in(body, ty, false)?),
					(None, Wants::Type(ty))
						if literal
							&& let Some(id) = self.types.array_id(ty)
							&& id.storage == storage =>
					{
						if capacity.is_none() {
							self.warning(
								codes::NEEDLESS_FROM,
								"The array type is already known here. Write the list literal directly",
								span,
							);
						}
						Some(Type::Array(id))
					}
					_ => None,
				};
				(self.array_source(body, index, storage, expected)?, capacity)
			}
		};
		if !source.effects.completes {
			return Some(source.at(span));
		}
		let mut statements = Vec::new();
		let mut effects = source.effects;
		let held = source.expression.clone();
		let saved = self.bind_argument(
			body,
			result,
			source.stored_collection(&self.types),
			&mut statements,
		)?;
		if let Some(index) = capacity {
			let mut size = self.integer();
			size.minimum = Integer::ZERO;
			let hint = self.after_arguments(body, [&held], |checker, body| {
				checker.value(body, index, Wants::Type(Type::Integer(size)))
			})?;
			effects = effects.then(hint.effects);
			statements.push(Statement::Expression(hint.expression));
			if !effects.completes {
				return Some(Value::stopped(statements, effects, span));
			}
		}
		let mut copy = self.local_value(body, saved, span)?;
		copy.expression.kind = ExpressionKind::Sequence(Block {
			statements,
			result: Some(Box::new(copy.expression.clone())),
		});
		copy.effects = effects;
		Some(copy)
	}

	fn array_source(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		storage: ArrayStorage,
		expected: Option<Type>,
	) -> Option<(Value, Type)> {
		let wants = expected.map_or(Wants::Value, Wants::ArraySource);
		let source = self.value(body, index, wants)?;
		if !source.effects.completes {
			return Some((source, Type::Never));
		}
		if let Type::Table(id) = source.value_type() {
			let item = self.types.table_item(id);
			let result = match expected {
				Some(expected) => expected,
				None => self.checked_array(item, storage, source.span())?,
			};
			return Some((self.collect_items(body, source, result)?, result));
		}
		if !matches!(source.value_type(), Type::Array(id) if !id.is_bytes()) {
			self.error(
				codes::TYPE_MISMATCH,
				format!(
					"Expected an array to copy, found {}",
					self.describe(source.value_type())
				),
				source.span(),
			);
			return None;
		};
		let id = self.types.array_id(source.value_type())?;
		if id.is_pool() || storage.is_pool() {
			let item = self.types.item_type(id);
			let result = expected.unwrap_or_else(|| self.types.array_with_storage(item, storage));
			self.inferred_type(result, source.span())?;
			self.checked_array(self.types.array_item(result)?, storage, source.span())?;
			return Some((self.collect_items(body, source, result)?, result));
		}
		let result = expected.unwrap_or_else(|| {
			self.types
				.array_with_storage(self.types.item_type(id), storage)
		});
		self.inferred_type(result, source.span())?;
		// Check the items in the source storage. Only the copy takes the new storage.
		let target = self
			.types
			.array_with_storage(self.types.array_item(result)?, id.storage);
		let source = self.typed(body, source, Wants::Type(target), false)?;
		Some((source, result))
	}
}

impl<'tree> Checker<'tree> {
	fn table_source(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		kind: TableKind,
		expected: Option<Type>,
	) -> Option<Value> {
		if let View::List(items) = syntax::view(self.tree, index) {
			let items = ListItems::Written(items);
			return self.list_literal(body, items, self.span(index), expected, Some(kind));
		}
		let source = self.value(body, index, Wants::Value)?;
		if !source.effects.completes {
			return Some(source);
		}
		let ty = self.inferred_type(source.value_type(), source.span())?;
		let Some(item) = self.types.collection_item(ty) else {
			self.error(
				codes::TYPE_MISMATCH,
				format!("Expected a collection, found {}", self.describe(ty)),
				source.span(),
			);
			return None;
		};
		let target = match expected {
			Some(target) => target,
			None => self.checked_table(item, kind, source.span())?,
		};
		self.collect_items(body, source, target)
	}

	/// An explicit conversion copies and checks each item in the new storage.
	pub(crate) fn collect_items(
		&mut self,
		body: &mut Body<'tree>,
		source: Value,
		target: Type,
	) -> Option<Value> {
		let empty = Value::new(ExpressionKind::Array(Vec::new()), target, source.span());
		self.append_items(body, source, empty)
	}

	pub(crate) fn append_items(
		&mut self,
		body: &mut Body<'tree>,
		source: Value,
		initial: Value,
	) -> Option<Value> {
		let span = source.span();
		let target = initial.value_type();
		let expected = self.types.collection_item(target)?;
		let (source, copies) = source.copy_source();
		let source = if copies {
			source
		} else {
			source.giving_items(&self.types, expected)
		};
		self.fold_collection(
			body,
			source,
			initial,
			|checker, body, _, result, item, _| {
				let is_rebuilt = checker.types.changes_records(item.value_type(), expected);
				let converted = checker.typed(body, item, Wants::Copy(expected), false)?;
				let converted = if is_rebuilt {
					converted
				} else {
					converted.copied()
				};
				let insert = checker.put_item(result, converted, span);
				Some(Block {
					statements: vec![Statement::Expression(insert.expression)],
					result: None,
				})
			},
		)
	}
}
