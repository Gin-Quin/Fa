//! Reserve a local function's table at its declaration. Once this block
//! has been checked we know the required slots, so their closures can take
//! their copies at the original declaration, including inside a loop.

use std::rc::Rc;

use fa_parser::{Name, SourceSpan};

use super::{Argument, Captures, Context, Definition, Entry, Source, Template};
use crate::check::Checker;
use crate::checked::{ExpressionKind, FunctionType, LocalId, ObjectId, Statement, Type};
use crate::functions::{LocalFunction, bind_function};
use crate::scopes::{Body, LocalKind};
use crate::syntax;
use crate::values::{Effects, Value};

/// The table of a local function, and the generic arguments of this instance.
#[derive(Clone)]
pub(crate) struct Instances {
	table: ObjectId,
	arguments: Vec<Argument>,
}

impl<'tree> Checker<'tree> {
	/// A later call can check the function again in the environment of its declaration.
	pub(crate) fn reserve_local(
		&mut self,
		body: &Body<'tree>,
		statement: usize,
		name: Name,
	) -> Instances {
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
		Instances {
			table: self.reserve_callback(formal, source, Context::capture(self), name.span()),
			arguments: Vec::new(),
		}
	}

	pub(crate) fn generic_local(
		&mut self,
		body: &mut Body<'tree>,
		statement: usize,
		name: Name,
	) -> Option<(Statement, Effects)> {
		let id = self.reserve_local(body, statement, name).table;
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
		selected.value = self.direct_instance(body, (id, selected.position), selected.value.span())?;
		Some(())
	}

	fn direct_instance(
		&mut self,
		body: &mut Body<'tree>,
		slot: (ObjectId, usize),
		span: SourceSpan,
	) -> Option<Value> {
		let entry = &mut self.generics.callbacks.get_mut(&slot.0)?.entries[slot.1];
		let local = if let Some(&local) = body.direct_instances.get(&slot) {
			local
		} else {
			let local = body.temporary(span, entry.value.value_type)?;
			body.direct_instances.insert(slot, local);
			bind_function(body, local, entry.declaration.clone()?, &entry.value)?;
			body.access.captures.share(local, entry.writes.clone());
			local
		};
		if self.loops.rehearsing.is_none() {
			entry.direct = Some(local);
		}
		self.local_value(body, local, span)
	}

	/// The instance of a local function whose parameters are those of `interface`.
	pub(crate) fn local_instance(
		&mut self,
		body: &mut Body<'tree>,
		instances: &Instances,
		interface: FunctionType,
		span: SourceSpan,
	) -> Option<(Value, LocalFunction)> {
		let mut arguments = instances.arguments.clone();
		arguments.push(Argument::Type(self.types.function_type(interface)));
		let (position, _) = self.nested(span, 1, |checker| {
			checker.callback_slot(instances.table, arguments, span)
		})?;
		let value = self.direct_instance(body, (instances.table, position), span)?;
		let entry = &self.generics.callbacks.get(&instances.table)?.entries[position];
		Some((value, entry.declaration.clone()?))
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
			let declared = match &statement {
				Statement::Declare { local, .. } => Some(*local),
				_ => None,
			};
			statements.push(statement);
			if let Some(local) = declared {
				self.declare_instances(body, local, statements);
			}
		}
		Some(())
	}

	/// The instances of a local function take their captures where it takes its own.
	fn declare_instances(
		&self,
		body: &mut Body<'tree>,
		function: LocalId,
		statements: &mut Vec<Statement>,
	) {
		let state = &body.locals[function.0 as usize];
		let stored = !state.direct_function;
		let Some(callback) = state
			.local_function
			.as_ref()
			.and_then(|declaration| declaration.instances.as_ref())
			.and_then(|instances| self.generics.callbacks.get(&instances.table))
		else {
			return;
		};
		for entry in &callback.entries {
			let Some(local) = entry.direct else {
				continue;
			};
			if stored {
				body.store_function(local);
			}
			statements.push(Statement::Declare {
				local,
				value: entry.value.clone(),
			});
		}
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
		let parameters = syntax::function_generics(self.tree, statement);
		let (generic, interface) = arguments.split_at(parameters.len());
		let expected = match interface {
			[Argument::Type(Type::Function(id))] => Some(self.types.function(*id).clone()),
			_ => None,
		};
		let value = self.in_context(context, |checker| {
			let slots = generic
				.iter()
				.cloned()
				.map(|value| Some((value, span)))
				.collect();
			checker.bind_generic_arguments(parameters, slots, span)?;
			captures.check(&scope, |scope| {
				let expected = expected.as_ref();
				let value =
					checker.with_declaration(scope, statement, expected, false, &mut declaration)?;
				writes = scope.access.captures.called(&value.expression);
				Some(value)
			})
		})?;
		if interface.is_empty()
			&& let Some(declaration) = &mut declaration
		{
			declaration.instances = Some(Instances {
				table: id,
				arguments: arguments.clone(),
			});
		}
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
