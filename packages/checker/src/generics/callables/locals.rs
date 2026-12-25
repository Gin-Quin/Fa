//! Reserve a local function's table at its declaration. Once this block
//! has been checked we know the required slots, so their closures can take
//! their copies at the original declaration, including inside a loop.

use std::rc::Rc;

use fa_parser::{Name, SourceSpan};

use super::{Argument, Captures, Context, Definition, Entry, Source, Template};
use crate::check::Checker;
use crate::checked::{ExpressionKind, ObjectId, Statement, Type};
use crate::functions::bind_function;
use crate::scopes::{Body, LocalKind};
use crate::syntax;
use crate::values::{Effects, Value};

impl<'tree> Checker<'tree> {
	pub(crate) fn generic_local(
		&mut self,
		body: &mut Body<'tree>,
		statement: usize,
		name: Name,
	) -> Option<(Statement, Effects)> {
		let formal = Template {
			scope: self.modules.current,
			name,
			owner: None,
			parameters: syntax::function_generics(self.tree, statement),
			definition: Definition::Function {
				statement,
				is_predicate: false,
			},
		};
		let source = Source::Local(Rc::new(body.clone()));
		let id = self.reserve_callback(formal, source, Context::capture(self), name.span());
		let local = self.declare(body, name, LocalKind::Let, Some(Type::Object(id)))?;
		let value = Value::new(
			ExpressionKind::Object(Vec::new()),
			Type::Object(id),
			name.span(),
		);
		Some((
			Statement::Declare {
				local,
				value: value.expression,
			},
			Effects::NONE,
		))
	}

	/// A direct call through the declaring frame can share the same live
	/// closure binding as a non-generic local function. A use as a value
	/// makes every specialization take its copies at declaration instead.
	pub(super) fn borrow_selection(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		selected: &mut super::Selection,
	) -> Option<()> {
		if selected.declaration.is_none() {
			return Some(());
		}
		let (source, id, _) = self.callback_at(body, index)?;
		if body.local(source)?.capture_from.is_some() {
			return self.store_selection(selected);
		}
		let entry = &mut self.generics.callbacks.get_mut(&id)?.entries[selected.position];
		let span = selected.value.span();
		let key = (id, selected.position);
		let local = if let Some(&local) = body.direct_instances.get(&key) {
			local
		} else {
			let local = body.temporary(span, selected.value.value_type())?;
			body.direct_instances.insert(key, local);
			bind_function(body, local, entry.declaration.clone()?, &entry.value)?;
			body.access.captures.share(local, entry.writes.clone());
			local
		};
		if self.loops.rehearsing.is_none() {
			entry.direct = Some(local);
		}
		selected.value = self.local_value(body, local, span)?;
		Some(())
	}

	/// The table keeps copies of the captures, so its functions cannot change them.
	pub(super) fn store_selection(&mut self, selected: &super::Selection) -> Option<()> {
		let table = self.generics.callbacks.get_mut(&selected.table)?;
		table.escapes = true;
		// The callback of an abstract check has a type but no closure.
		if let Some(entry) = table.entries.get(selected.position) {
			let writes = entry.writes.clone();
			self.reject_captured_writes(&writes);
		}
		Some(())
	}

	pub(crate) fn finish_generic_locals(
		&mut self,
		body: &mut Body<'tree>,
		statements: &mut Vec<Statement>,
	) -> Option<()> {
		if self.generics.callbacks.is_empty() {
			return Some(());
		}
		for mut statement in std::mem::take(statements) {
			if let Statement::Declare {
				local: table,
				value,
			} = &mut statement
				&& let Type::Object(id) = value.value_type
				&& let Some(callback) = self.generics.callbacks.get(&id)
				&& matches!(callback.source, Source::Local(_))
				&& let Definition::Function {
					statement: index, ..
				} = callback.formal.definition
			{
				if callback.escapes {
					for local in callback.entries.iter().filter_map(|entry| entry.direct) {
						body.store_function(local);
					}
					// Even a direct call reads the snapshot taken at the
					// declaration. Construct each specialization just once.
					let bindings = callback
						.entries
						.iter()
						.enumerate()
						.filter_map(|(i, entry)| {
							let local = entry.direct?;
							let source = Value::new(
								ExpressionKind::Local(*table),
								Type::Object(id),
								entry.value.span,
							);
							Some(Statement::Declare {
								local,
								value: source.field(i, entry.value.value_type).expression,
							})
						})
						.collect::<Vec<_>>();
					*value = self.callback_argument(body, id, index)?.expression;
					statements.push(statement);
					statements.extend(bindings);
					continue;
				}
				for entry in &callback.entries {
					if let Some(local) = entry.direct {
						statements.push(Statement::Declare {
							local,
							value: entry.value.clone(),
						});
					}
				}
				if callback.entries.iter().all(|entry| entry.direct.is_some()) {
					callback.captures.apply(body);
					continue;
				}
				*value = self.callback_argument(body, id, index)?.expression;
			}
			statements.push(statement);
		}
		Some(())
	}

	pub(super) fn local_slot(
		&mut self,
		id: ObjectId,
		arguments: Vec<Argument>,
		statement: usize,
		scope: Rc<Body<'tree>>,
		context: Context,
		span: SourceSpan,
	) -> Option<(usize, Type)> {
		let mut captures = Captures::default();
		let mut declaration = None;
		let mut writes = Vec::new();
		let value = self.in_context(context, |checker| {
			let parameters = syntax::function_generics(checker.tree, statement);
			let slots = arguments
				.iter()
				.cloned()
				.map(|value| Some((value, span)))
				.collect();
			checker.bind_generic_arguments(parameters, slots, span)?;
			captures.check(&scope, |scope| {
				let value =
					checker.with_declaration(scope, statement, None, false, &mut declaration)?;
				writes = scope.access.captures.called(&value.expression);
				Some(value)
			})
		})?;
		let ty = value.value_type();
		let position = self.types.callback_slot(id, ty);
		let callback = self.generics.callbacks.get_mut(&id)?;
		callback.entries.push(Entry {
			direct: None,
			arguments,
			value: value.expression,
			declaration,
			writes,
		});
		callback.captures.add(captures);
		Some((position, ty))
	}
}
