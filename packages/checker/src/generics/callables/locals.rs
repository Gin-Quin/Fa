//! An instance of a local function is a hidden local of the body that declares the function.
//! The bodies inside it capture this local like the function itself.

use std::collections::HashMap;
use std::rc::Rc;

use fa_parser::{Name, SourceSpan};

use super::{Argument, Captures, Context, Definition, Selection, Slot, Source, Template};
use crate::check::Checker;
use crate::checked::{
	Expression, ExpressionKind, FunctionType, LocalId, ObjectId, Statement, Type,
};
use crate::codes;
use crate::functions::{LocalDeclaration, LocalFunction, bind_function};
use crate::iteration::place;
use crate::scopes::{Body, LocalKind};
use crate::statements::initialize;
use crate::syntax;
use crate::values::{Effects, Value};

/// The table of a local function, and the generic arguments of this instance.
#[derive(Clone)]
pub(crate) struct Instances {
	table: ObjectId,
	arguments: Vec<Argument>,
}

impl Instances {
	/// Name other code around the function: the default of this parameter, or this lambda.
	pub(crate) fn select(&mut self, code: usize, ty: Option<Type>) {
		self.arguments.push(Argument::Supplied(code));
		self.arguments.extend(ty.map(Argument::Type));
	}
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

	/// The declared local only names the table: its instances hold the closures.
	pub(crate) fn generic_local(
		&mut self,
		body: &mut Body<'tree>,
		statement: usize,
		name: Name,
	) -> Option<(Statement, Effects)> {
		let id = self.reserve_local(body, statement, name).table;
		let borrowed: Vec<_> = (self.names(statement).into_iter())
			.filter_map(|name| body.lookup(self.text(name)))
			.filter(|&local| !body.is_module(local))
			.collect();
		let ty = Type::Object(id);
		let local = self.declare(body, name, LocalKind::Let, Some(ty))?;
		body.borrow_captures(local, borrowed.into_iter().map(|source| (source, false)));
		let value = Value::new(ExpressionKind::Object(Vec::new()), ty, name.span());
		let value = value.expression;
		Some((Statement::Declare { local, value }, Effects::NONE))
	}

	/// A call reads the current captures of a local function. Any other use stores it, so
	/// all its instances take their copies at its declaration.
	pub(super) fn use_selection(
		&mut self,
		body: &mut Body<'tree>,
		mut selected: Selection,
		borrowed: bool,
	) -> Option<Selection> {
		if selected.declaration.is_none() {
			body.mark_read(selected.source);
			if !borrowed {
				body.store_function(selected.source);
			}
			return Some(selected);
		}
		let local = self.instance(body, selected.slot)?;
		if !borrowed {
			self.store_instance(body, selected.slot)?;
		}
		selected.value = self.local_value(body, local, selected.value.span())?;
		Some(selected)
	}

	pub(super) fn store_instance(&mut self, body: &mut Body<'tree>, slot: Slot) -> Option<()> {
		let local = self.instance(body, slot)?;
		body.store_function(local);
		self.generics.callbacks.get_mut(&slot.table)?.escapes = true;
		Some(())
	}

	/// The local that holds this instance in `body`.
	pub(super) fn instance(&mut self, body: &mut Body<'tree>, slot: Slot) -> Option<LocalId> {
		if let Some(&local) = body.instances.get(&slot) {
			return Some(local);
		}
		let callback = self.generics.callbacks.get(&slot.table)?;
		let Source::Local(declaring) = &callback.source else {
			return None;
		};
		let entry = &callback.entries[slot.position];
		let local = if body.depth() > declaring.depth() {
			let mut outer = body.outer.take()?;
			let local = self.instance(&mut outer, slot).and_then(|source| {
				let first = body.locals.len();
				let local = self.environment(body, &outer, source)?;
				self.share_environment(body, &outer, first)?;
				Some(local)
			});
			body.outer = Some(outer);
			local?
		} else if let Some(declaration) = entry.declaration.clone() {
			let name = callback.formal.name;
			let value = self.instance_value(body, slot)?;
			let mut declared = body.locals.iter_mut();
			// Each turn of an `@for` declares the function again.
			if let Some(function) = declared.rfind(|state| state.name_span == name.span()) {
				function.is_read = true;
			}
			let local = body.hidden(self.text(name), name.span(), value.value_type)?;
			bind_function(body, local, declaration, &value)?;
			let value = Value::new(value.kind, value.value_type, value.span);
			initialize(self, body, local, value, None);
			local
		} else {
			place(entry.value.as_ref()?, None)?
		};
		body.instances.insert(slot, local);
		Some(local)
	}

	/// The closure of an instance was checked in a copy of the body around it. The instances
	/// that it calls have other locals in `body`.
	pub(super) fn instance_value(
		&mut self,
		body: &mut Body<'tree>,
		slot: Slot,
	) -> Option<Expression> {
		let entry = &self.generics.callbacks.get(&slot.table)?.entries[slot.position];
		let mut value = entry.value.clone()?;
		let mut locals = HashMap::new();
		for (copied, slot) in entry.instances.clone() {
			let local = self.instance(body, slot)?;
			body.mark_read(local);
			locals.insert(copied, local);
		}
		rename(&mut value, &locals);
		Some(value)
	}

	/// The instance of a local function, whose parameters are those of `interface` if any.
	pub(crate) fn local_instance(
		&mut self,
		body: &mut Body<'tree>,
		instances: &Instances,
		interface: Option<FunctionType>,
		span: SourceSpan,
	) -> Option<(Value, LocalFunction)> {
		let mut arguments = instances.arguments.clone();
		let interface = interface.map(|interface| self.add_signature(interface));
		arguments.extend(interface.map(Argument::Type));
		let table = instances.table;
		let (position, _) = self.nested(span, 1, |checker| {
			checker.callback_slot(table, arguments, span)
		})?;
		let local = self.instance(body, Slot { table, position })?;
		let value = self.local_value(body, local, span)?;
		let declaration = body.local(local)?.local_function.clone()?;
		Some((value, *declaration))
	}

	/// The local that a default lends from the body around its function.
	pub(crate) fn lent_local(
		&mut self,
		body: &mut Body<'tree>,
		instances: &Instances,
		span: SourceSpan,
	) -> Option<LocalId> {
		let table = instances.table;
		let (position, _) = self.callback_slot(table, instances.arguments.clone(), span)?;
		self.instance(body, Slot { table, position })
	}

	/// Check a default that reads what is around its function, once.
	pub(crate) fn default_closure(
		&mut self,
		instances: &Instances,
		span: SourceSpan,
	) -> Option<LocalFunction> {
		let table = instances.table;
		let (position, _) = self.callback_slot(table, instances.arguments.clone(), span)?;
		(self.generics.callbacks.get(&table)?.entries[position].declaration).clone()
	}

	/// Keep in the table a local that a default names, for the bodies inside to capture it.
	pub(crate) fn lend_around(&mut self, instances: &Instances, value: Value) -> Option<()> {
		let table = instances.table;
		let slots = &self.generics.callbacks.get(&table)?.slots;
		if !slots.contains_key(&instances.arguments) {
			let captures = Captures {
				reads: vec![place(&value.expression, None)?],
				..Captures::default()
			};
			let ty = value.value_type();
			let slot = self.add_slot(table, None, ty, Some(value.expression), None, captures);
			let slots = &mut self.generics.callbacks.get_mut(&table)?.slots;
			slots.insert(instances.arguments.clone(), slot);
		}
		Some(())
	}

	/// The instances of a local function take their captures where it takes its own.
	pub(crate) fn declare_instances(
		&mut self,
		body: &mut Body<'tree>,
		statements: &mut Vec<Statement>,
	) -> Option<()> {
		if self.generics.callbacks.is_empty() {
			return Some(());
		}
		for statement in std::mem::take(statements) {
			let declared = match statement {
				Statement::Declare { local, .. } => self.declared_table(body, local),
				_ => None,
			};
			let Some((table, function)) = declared else {
				statements.push(statement);
				continue;
			};
			let callback = &self.generics.callbacks[&table];
			let entries = callback.entries.len();
			let stored = match function {
				Some(function) => !body.local(function)?.direct_function,
				None => callback.escapes,
			};
			callback.captures.apply(body);
			for position in 0..entries {
				let slot = Slot { table, position };
				let Some(&local) = body.instances.get(&slot) else {
					continue;
				};
				let entry = &self.generics.callbacks.get(&table)?.entries[position];
				if entry.declaration.is_none() {
					if stored {
						self.error(
							codes::CAPTURE_WRITE,
							"This function is also stored, with copies of what is around it, so a call can't lend this place. Give the argument in each call",
							entry.value.as_ref()?.span,
						);
					}
					continue;
				}
				if stored {
					body.store_function(local);
				}
				let value = self.instance_value(body, slot)?;
				statements.push(Statement::Declare { local, value });
			}
			if function.is_some() {
				statements.push(statement);
			}
		}
		Some(())
	}

	/// The table of the function that this local declares, with the local if it also holds
	/// the function. An alias names the same table.
	fn declared_table(&self, body: &Body, local: LocalId) -> Option<(ObjectId, Option<LocalId>)> {
		let state = body.local(local)?;
		let (table, function) = match (state.value_type, &state.local_function) {
			(Some(Type::Object(id)), _) => (id, None),
			(_, Some(function)) => (function.instances.as_ref()?.table, Some(local)),
			_ => return None,
		};
		let callback = self.generics.callbacks.get(&table)?;
		let declares = matches!(callback.source, Source::Local(_))
			&& callback.formal.name.span() == state.name_span;
		declares.then_some((table, function))
	}

	pub(super) fn local_slot(
		&mut self,
		id: ObjectId,
		arguments: &[Argument],
		statement: usize,
		scope: &Body<'tree>,
		context: Context,
		span: SourceSpan,
	) -> Option<(usize, Type)> {
		let mut captures = Captures::default();
		let parameters = syntax::function_generics(self.tree, statement);
		let (generic, rest) = arguments.split_at(parameters.len());
		let (code, interface) = match rest {
			[Argument::Supplied(code), interface @ ..] => (Some(*code), interface),
			interface => (None, interface),
		};
		let mut declaration = LocalDeclaration {
			instances: Some(Instances {
				table: id,
				arguments: arguments[..arguments.len() - interface.len()].to_vec(),
			}),
			default: code,
			..LocalDeclaration::default()
		};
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
			captures.check(scope, |scope| {
				let expected = expected.as_ref();
				let Some(lambda) = code.filter(|&code| syntax::lambda(checker.tree, code)) else {
					let declaration = &mut declaration;
					return checker.with_declaration(
						scope,
						statement,
						expected,
						false,
						declaration,
					);
				};
				let value = checker.lending(scope, lambda, |checker, scope| {
					checker.lambda(scope, lambda, expected, false)
				})?;
				declaration.function = Some(LocalFunction::held(scope, &value.expression, None));
				Some(value)
			})
		})?;
		let ty = value.value_type();
		self.add_slot(
			id,
			None,
			ty,
			Some(value.expression),
			declaration.function,
			captures,
		)
	}
}

/// Name the locals of another body, also inside the adapters of a function.
fn rename(value: &mut Expression, locals: &HashMap<LocalId, LocalId>) {
	match &mut value.kind {
		ExpressionKind::Local(local) => *local = *locals.get(local).unwrap_or(local),
		ExpressionKind::Closure(_, captures) => {
			for capture in captures {
				rename(capture, locals);
			}
		}
		_ => {}
	}
}
