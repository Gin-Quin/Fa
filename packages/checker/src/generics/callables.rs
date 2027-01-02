//! A concrete callback expectation fixes the generic parameters of a lambda.
//! The enclosing declaration's own bindings stay in scope for its body.

use std::collections::HashMap;
use std::rc::Rc;

use fa_parser::{Name, SourceSpan};

use super::{Argument, Context, Definition, Instance, Template, Usage};
use crate::access::Write;
use crate::check::Checker;
use crate::checked::{
	Category, Expression, ExpressionKind, FunctionId, FunctionType, LocalId, ObjectId, ObjectPart,
	Type,
};
use crate::codes;
use crate::functions::{LocalDeclaration, LocalFunction};
use crate::scopes::{Body, Rehearsal, ReturnRule};
use crate::syntax::{self, Parameter, View};
use crate::values::{Value, Wants};

mod locals;

pub(crate) use locals::Instances;

impl<'tree> Checker<'tree> {
	pub(crate) fn generic_storage(&mut self, index: usize) {
		self.error(
			codes::GENERIC_STORAGE,
			"A generic function type is only valid on a parameter of a named function",
			self.span(index),
		);
	}

	pub(crate) fn generic_lambda(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		expected: &FunctionType,
		inferred: Option<Wants>,
	) -> Option<Value> {
		let span = self.span(index);
		let parameters = syntax::function_generics(self.tree, index);
		let template = Template {
			scope: self.modules.current,
			name: Name::default(),
			owner: None,
			parameters,
			definition: Definition::Function {
				statement: index,
				is_predicate: false,
			},
		};
		let usage = Usage::Callback(
			&expected.parameters,
			inferred.is_none().then_some(expected.result),
		);
		let mut slots = vec![None; parameters.len()];
		self.infer_arguments(template, usage, &mut slots, span)?;
		let old = self.generics.active.0.len();
		let value = self
			.bind_generic_arguments(parameters, slots, span)
			.and_then(|_| {
				self.with_declaration(
					body,
					index,
					Some(expected),
					inferred,
					&mut LocalDeclaration::default(),
				)
			});
		self.generics.active.0.truncate(old);
		value
	}
}

/// Generic callbacks are compile-time parameters. Their runtime argument
/// is an ordinary record of closures, one for each concrete signature used
/// by this receiver. Forwarding to a new receiver can widen its signature.
pub(super) struct Callback<'tree> {
	formal: Template<'tree>,
	receiver: Context,
	span: SourceSpan,
	source: Source<'tree>,
	context: Context,
	/// The facts around the source are those of a rehearsal.
	rehearsing: bool,
	/// The answer for each list of arguments: `None` after an error, which is said once.
	slots: HashMap<Vec<Argument>, Option<(usize, Type)>>,
	entries: Vec<Entry>,
	captures: Captures,
	escapes: bool,
}

/// What the closures of a table use from the function around them.
#[derive(Default)]
struct Captures {
	reads: Vec<LocalId>,
	stored: Vec<LocalId>,
	followed: Vec<LocalId>,
	/// The hidden locals that only the copy of the body has.
	instances: Vec<(LocalId, Slot)>,
	/// What the closure of a lambda changes around it.
	writes: Option<(FunctionId, Vec<Write>)>,
}

impl Captures {
	/// Check a closure in a copy of its body, and note what it uses there.
	fn check<'tree, T>(
		&mut self,
		body: &Body<'tree>,
		check: impl FnOnce(&mut Body<'tree>) -> Option<T>,
	) -> Option<T> {
		let mut scope = body.clone();
		for state in &mut scope.locals {
			state.is_read = false;
		}
		let value = check(&mut scope)?;
		for (i, (state, before)) in scope.locals.iter().zip(&body.locals).enumerate() {
			let local = LocalId(i as u32);
			if state.is_read {
				self.reads.push(local);
			}
			if before.direct_function && !state.direct_function {
				self.stored.push(local);
			}
			if state.is_followed {
				self.followed.push(local);
			}
		}
		let added = scope.instances.iter();
		let added = added.filter(|(slot, _)| !body.instances.contains_key(slot));
		self.instances = added.map(|(&slot, &local)| (local, slot)).collect();
		self.instances.sort_unstable_by_key(|&(local, _)| local);
		Some(value)
	}

	/// Checking a recursive closure can add to the same table.
	fn add(&mut self, other: Self) {
		self.reads.extend(other.reads);
		self.stored.extend(other.stored);
		self.followed.extend(other.followed);
	}

	fn apply(&self, body: &mut Body) {
		for &local in &self.reads {
			body.mark_read(local);
		}
		for &local in &self.stored {
			body.store_function(local);
		}
		for local in &self.followed {
			body.locals[local.0 as usize].is_followed = true;
		}
	}
}

/// One closure of a table.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Slot {
	table: ObjectId,
	position: usize,
}

struct Entry {
	/// `None` when the code is refused.
	value: Option<Expression>,
	writes: Option<(FunctionId, Vec<Write>)>,
	/// The instances that the value names by locals of a copied body.
	instances: Vec<(LocalId, Slot)>,
	/// `None` for a place that the default of a parameter lends.
	declaration: Option<LocalFunction>,
}

struct Selection {
	/// The name that designates the table.
	source: LocalId,
	slot: Slot,
	value: Value,
	declaration: Option<LocalFunction>,
}

#[derive(Clone)]
enum Source<'tree> {
	/// Only for checking declarations after detaching the runtime program.
	Abstract,
	Named(Template<'tree>),
	Local(Rc<Body<'tree>>),
	Lambda {
		index: usize,
		body: Rc<Body<'tree>>,
	},
	Forward(LocalId, ObjectId),
}

pub(super) struct Pending<'tree> {
	formal: Template<'tree>,
	source: Source<'tree>,
	context: Context,
	span: SourceSpan,
}

impl<'tree> Checker<'tree> {
	fn callback_formal(&self, index: usize) -> Option<Template<'tree>> {
		let Parameter::Typed {
			name,
			type_expression: statement,
			..
		} = syntax::parameter(self.tree, index)
		else {
			return None;
		};
		let parameters = syntax::function_generics(self.tree, statement);
		(!parameters.is_empty()).then_some(Template {
			scope: self.modules.current,
			name,
			owner: None,
			parameters,
			definition: Definition::Function {
				statement,
				is_predicate: false,
			},
		})
	}

	pub(crate) fn has_generic_callbacks(&self, statement: usize) -> bool {
		syntax::specialized_signature(self.tree, statement).is_some_and(|sig| {
			sig.parameters
				.iter()
				.any(|&p| self.callback_formal(p).is_some())
		})
	}

	pub(crate) fn callback_parameter(&self, name: Name) -> Option<Type> {
		self.generics
			.active
			.0
			.iter()
			.find_map(|&(declared, ref argument)| match argument {
				Argument::Type(Type::Object(id))
					if declared == name && self.is_callback_table(*id) =>
				{
					Some(Type::Object(*id))
				}
				_ => None,
			})
	}

	pub(crate) fn is_callback_table(&self, id: ObjectId) -> bool {
		self.generics.callbacks.contains_key(&id)
	}

	pub(crate) fn callback_at(
		&self,
		body: &Body,
		index: usize,
	) -> Option<(LocalId, ObjectId, &'tree [usize])> {
		if self.generics.callbacks.is_empty() {
			return None;
		}
		let (target, explicit) = syntax::application(self.tree, index).unwrap_or((index, &[]));
		let View::Name(name) = syntax::view(self.tree, target) else {
			return None;
		};
		let local = body.lookup(self.text(name))?;
		let Type::Object(id) = body.local(local)?.value_type? else {
			return None;
		};
		self.is_callback_table(id).then_some((local, id, explicit))
	}

	pub(super) fn callback_arguments(
		&mut self,
		template: Template<'tree>,
		usage: &Usage<'_, 'tree>,
		span: SourceSpan,
	) -> Option<Vec<Pending<'tree>>> {
		let mut callbacks = Vec::new();
		let Definition::Function { statement, .. } = template.definition else {
			return Some(callbacks);
		};
		let Some(signature) = syntax::specialized_signature(self.tree, statement) else {
			return Some(callbacks);
		};
		for (position, &node) in signature.parameters.iter().enumerate() {
			let Some(formal) = self.callback_formal(node) else {
				continue;
			};
			let Usage::Call(body, arguments, offset, _) = usage else {
				self.generic_storage(statement);
				return None;
			};
			let Some(index) =
				arguments.iter().enumerate().find_map(
					|(i, &node)| match syntax::supplied_argument(self.tree, node) {
						Some((name, value)) => {
							(self.text(name) == self.text(formal.name)).then_some(value)
						}
						None => (i + offset == position).then_some(node),
					},
				)
			else {
				self.error(
					codes::MISSING_ARGUMENT,
					format!("Pass a generic function for `{}`", self.text(formal.name)),
					span,
				);
				return None;
			};
			let source = if let Some((local, id, [])) = self.callback_at(body, index) {
				Source::Forward(local, id)
			} else if let Some((function, None)) = self.generic_at(Some(body), index)
				&& function.is_function()
				&& !function.parameters.is_empty()
			{
				Source::Named(function)
			} else if syntax::lambda(self.tree, index)
				&& (!syntax::function_generics(self.tree, index).is_empty()
					|| syntax::specialized_signature(self.tree, index).is_some_and(|signature| {
						signature.parameters.iter().all(|&p| {
							matches!(syntax::parameter(self.tree, p), Parameter::Untyped(_))
						})
					})) {
				Source::Lambda {
					index,
					body: Rc::new((*body).clone()),
				}
			} else {
				self.error(
					codes::GENERIC_REQUIRED,
					"Pass a generic function or a lambda with inferred parameter types",
					self.span(index),
				);
				return None;
			};
			callbacks.push(Pending {
				formal,
				source,
				context: Context::capture(self),
				span: self.span(index),
			});
		}
		Some(callbacks)
	}

	/// A concrete call might use just one type. Check each local declaration
	/// and each supplied function against the full generic interface as well.
	/// These additional instances live only in the detached validation pass.
	pub(super) fn check_callback_bodies(&mut self) {
		let mut tables: Vec<_> = self.generics.callbacks.keys().copied().collect();
		tables.sort_unstable();
		for id in tables {
			let callback = &self.generics.callbacks[&id];
			let (formal, span) = (callback.formal, callback.span);
			if formal.parameters.is_empty() || callback.rehearsing {
				continue;
			}
			self.in_context(callback.receiver.clone(), |checker| {
				let first = checker.generics.active.0.len();
				let Some(choices) = checker.abstract_bindings(formal.parameters) else {
					return;
				};
				for bindings in choices {
					let arguments = bindings.0[first..]
						.iter()
						.map(|(_, arg)| arg.clone())
						.collect();
					checker.generics.active = bindings;
					checker.callback_slot(id, arguments, span);
				}
			});
		}
	}

	/// A declaration must work for any callback satisfying its written
	/// interface. Its abstract slots need types but no closure bodies.
	pub(super) fn abstract_callbacks(
		&mut self,
		statement: usize,
		key: &mut Vec<Argument>,
	) -> Option<()> {
		let Some(signature) = syntax::specialized_signature(self.tree, statement) else {
			return Some(());
		};
		let pending: Vec<_> = signature
			.parameters
			.iter()
			.filter_map(|&node| {
				let formal = self.callback_formal(node)?;
				Some(Pending {
					formal,
					source: Source::Abstract,
					context: Context::capture(self),
					span: self.span(node),
				})
			})
			.collect();
		for callback in &pending {
			let formal = callback.formal;
			let Definition::Function { statement, .. } = formal.definition else {
				continue;
			};
			// A signature can be invalid even when the parameter isn't read.
			self.in_context(callback.context.clone(), |checker| {
				for bindings in checker.abstract_bindings(formal.parameters)? {
					checker.generics.active = bindings;
					checker.concrete_function_type(statement)?;
				}
				Some(())
			})?;
		}
		self.bind_callbacks(pending, key)
	}

	pub(super) fn bind_callbacks(
		&mut self,
		callbacks: Vec<Pending<'tree>>,
		key: &mut Vec<Argument>,
	) -> Option<()> {
		for Pending {
			formal,
			source,
			context,
			span,
		} in callbacks
		{
			// A recursive call forwarding the same parameter under the same
			// generic bindings already has the required callback table.
			if let Source::Forward(_, id) = source
				&& self.generics.callbacks.get(&id)?.formal.name == formal.name
				&& self
					.generics
					.active
					.0
					.iter()
					.all(|binding| context.bindings.0.contains(binding))
			{
				let value = Argument::Type(Type::Object(id));
				self.generics.active.0.push((formal.name, value.clone()));
				key.push(value);
				continue;
			}
			let visible;
			let actual = match source {
				Source::Abstract => &[][..],
				Source::Local(_) => {
					unreachable!("a local declaration is passed by forwarding its slots")
				}
				Source::Named(template) => {
					visible = self.visible_parameters(template);
					&visible
				}
				Source::Lambda { index, .. } => syntax::function_generics(self.tree, index),
				Source::Forward(_, id) => self.generics.callbacks.get(&id)?.formal.parameters,
			};
			if !actual.is_empty()
				&& !self.compatible_constraints(formal.parameters, actual, &source, &context)?
			{
				self.error(
					codes::GENERIC_CONSTRAINT,
					"The callback must accept every generic argument allowed by this parameter",
					span,
				);
				return None;
			}
			let id = self.callback_table(formal, source, context, span);
			let value = Argument::Type(Type::Object(id));
			self.generics.active.0.push((formal.name, value.clone()));
			key.push(value);
		}
		Some(())
	}

	/// The table of the code at this place. A later pass of a loop or of a recursive function
	/// knows other facts, so it checks the code again. The functions that received the table
	/// name its slots, so it keeps them.
	fn callback_table(
		&mut self,
		formal: Template<'tree>,
		source: Source<'tree>,
		context: Context,
		span: SourceSpan,
	) -> ObjectId {
		let place = (formal.name, (self.modules.turn(), span.start));
		if let Some(&id) = self.loops.callbacks.get(&place)
			&& let Some(callback) = self.generics.callbacks.get_mut(&id)
			&& callback.receiver.bindings == self.generics.active
		{
			(callback.source, callback.context) = (source, context);
			callback.rehearsing = self.loops.is_rehearsal();
			callback.captures = Captures::default();
			self.check_slots(id);
			return id;
		}
		let id = self.reserve_callback(formal, source, context, span);
		self.loops.callbacks.insert(place, id);
		id
	}

	fn reserve_callback(
		&mut self,
		formal: Template<'tree>,
		source: Source<'tree>,
		context: Context,
		span: SourceSpan,
	) -> ObjectId {
		let identity = self.generated_identity();
		let id = self.types.callback_table(identity);
		let receiver = Context::capture(self);
		self.generics.callbacks.insert(
			id,
			Callback {
				formal,
				receiver,
				span,
				source,
				context,
				rehearsing: self.loops.is_rehearsal(),
				slots: HashMap::new(),
				entries: Vec::new(),
				captures: Captures::default(),
				escapes: false,
			},
		);
		id
	}

	/// Checks again the code of each slot.
	fn check_slots(&mut self, id: ObjectId) {
		let callback = &self.generics.callbacks[&id];
		let (formal, span) = (callback.formal, callback.span);
		let slots = callback.slots.iter();
		let slots =
			slots.filter_map(|(arguments, slot)| Some((slot.as_ref()?.0, arguments.clone())));
		let mut slots: Vec<_> = slots.collect();
		slots.sort_unstable_by_key(|&(position, _)| position);
		self.in_context(callback.receiver.clone(), |checker| {
			let first = checker.generics.active.0.len();
			for (_, arguments) in slots {
				let given = arguments
					.iter()
					.map(|argument| Some((argument.clone(), span)));
				checker.bind_generic_arguments(formal.parameters, given.collect(), span);
				checker.compile_slot(id, &arguments, span);
				checker.generics.active.0.truncate(first);
			}
		});
	}

	fn constraint_alternatives(&mut self, bound: usize) -> Option<Vec<Type>> {
		let one = [bound];
		let bounds = match syntax::view(self.tree, bound) {
			View::Union(items) => items,
			_ => &one,
		};
		bounds
			.iter()
			.map(|&item| self.written_type(item, false))
			.collect()
	}

	fn compatible_constraints(
		&mut self,
		required: &[usize],
		actual: &[usize],
		source: &Source,
		context: &Context,
	) -> Option<bool> {
		if required.len() != actual.len() {
			return Some(false);
		}
		for (&required, &actual) in required.iter().zip(actual) {
			let (expected, bound, _) = syntax::generic_parameter(self.tree, required)?;
			let (given, constraint, _) = syntax::generic_parameter(self.tree, actual)?;
			if self.type_parameter(expected) != self.type_parameter(given) {
				return Some(false);
			}
			if let Some(constraint) = constraint {
				let Some(bound) = bound else {
					return Some(false);
				};
				let required = self.constraint_alternatives(bound)?;
				let accepted = match source {
					Source::Named(template) => {
						self.in_scope(template.scope, |c| c.constraint_alternatives(constraint))?
					}
					_ => {
						self.in_context(context.clone(), |c| c.constraint_alternatives(constraint))?
					}
				};
				if !required.iter().all(|&required| {
					accepted
						.iter()
						.any(|&bound| self.types.accepts(bound, required))
				}) {
					return Some(false);
				}
			}
		}
		Some(true)
	}
}

impl<'tree> Checker<'tree> {
	pub(crate) fn callback_argument(
		&mut self,
		body: &mut Body<'tree>,
		id: ObjectId,
		index: usize,
	) -> Option<Value> {
		let lent = body.access.captures.borrowed == Some(index);
		if let Some((local, source, [])) = self.callback_at(body, index)
			&& source == id
		{
			if !lent {
				body.store_function(local);
			}
			return self.local_value(body, local, self.span(index));
		}
		let callback = self.generics.callbacks.get(&id)?;
		callback.captures.apply(body);
		if !lent {
			for &local in &callback.captures.reads {
				body.store_capture(local);
			}
		}
		let entries = callback.entries.len();
		let mut parts = Vec::with_capacity(entries);
		for position in 0..entries {
			let slot = Slot {
				table: id,
				position,
			};
			let value = self.slot_argument(body, slot, lent)?;
			parts.push(ObjectPart::Value(position, value));
		}
		Some(Value::new(
			ExpressionKind::Object(parts),
			Type::Object(id),
			self.span(index),
		))
	}

	/// The closure of one slot, where the function that receives the table is called. A stored
	/// one takes its copies like any stored closure.
	fn slot_argument(
		&mut self,
		body: &mut Body<'tree>,
		slot: Slot,
		lent: bool,
	) -> Option<Expression> {
		let value = self.instance_value(body, slot)?;
		let callback = self.generics.callbacks.get(&slot.table)?;
		let forwards = matches!(callback.source, Source::Forward(..));
		let entry = &callback.entries[slot.position];
		if let Some((function, writes)) = entry.writes.clone() {
			body.access.captures.register(function, writes);
		}
		if lent {
			return Some(value);
		}
		let instances = entry.instances.clone();
		self.reject_captured_writes(&body.access.captures.called(&value));
		self.kept_closure(body, &value, false, |_| false);
		for (_, slot) in instances {
			if forwards {
				self.store_instance(body, slot)?;
			} else {
				let local = self.instance(body, slot)?;
				body.store_capture(local);
			}
		}
		Some(value)
	}

	pub(crate) fn callback_instance(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		usage: Usage<'_, 'tree>,
	) -> Option<Value> {
		let borrowed =
			matches!(usage, Usage::Callback(..)) || body.access.captures.borrowed == Some(index);
		let selected = self.select_callback(body, index, usage)?;
		let selected = self.use_selection(body, selected, borrowed)?;
		self.public_selection(selected)
	}

	fn public_selection(&mut self, selected: Selection) -> Option<Value> {
		match selected.declaration {
			Some(local) => self.public_local_reference(selected.value, &local),
			None => Some(selected.value),
		}
	}

	pub(crate) fn call_callback_instance(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		arguments: &[usize],
		wants: Wants,
		span: SourceSpan,
	) -> Option<Value> {
		let usage = Usage::Call(body, arguments, 0, wants);
		let selected = self.select_callback(body, index, usage)?;
		let name = body.local(selected.source)?.name.clone();
		let selected = self.use_selection(body, selected, true)?;
		match selected.declaration {
			Some(declaration) => {
				self.call_local_value(body, &name, &declaration, selected.value, arguments, span)
			}
			None => self.indirect_call(body, selected.value, arguments, span),
		}
	}

	fn select_callback(
		&mut self,
		body: &Body<'tree>,
		index: usize,
		usage: Usage<'_, 'tree>,
	) -> Option<Selection> {
		let span = self.span(index);
		let (local, id, explicit) = self.callback_at(body, index)?;
		let formal = self.generics.callbacks.get(&id)?.formal;
		if explicit.is_empty()
			&& !matches!(self.generics.callbacks.get(&id)?.source, Source::Local(_))
			&& matches!(usage, Usage::Reference(wants) if !matches!(wants.value(), Wants::Type(Type::Function(_))))
		{
			self.generic_storage(index);
			return None;
		}
		self.reflecting(Some(body), explicit, |checker| {
			let mut slots = checker.explicit_arguments(formal, explicit, span)?;
			if slots.iter().any(Option::is_none) {
				checker.infer_arguments(formal, usage, &mut slots, span)?;
			}
			checker.select_instance(local, id, slots, span)
		})
	}

	fn select_instance(
		&mut self,
		local: LocalId,
		id: ObjectId,
		slots: super::Slots,
		span: SourceSpan,
	) -> Option<Selection> {
		self.nested(span, 1, |checker| {
			let formal = checker.generics.callbacks.get(&id)?.formal;
			let old = checker.generics.active.0.len();
			let result = checker
				.bind_generic_arguments(formal.parameters, slots, span)
				.and_then(|arguments| checker.callback_slot(id, arguments, span));
			checker.generics.active.0.truncate(old);
			let (position, ty) = result?;
			let value = Value::new(ExpressionKind::Local(local), Type::Object(id), span);
			let declaration = checker
				.generics
				.callbacks
				.get(&id)?
				.entries
				.get(position)
				.and_then(|entry| entry.declaration.clone());
			Some(Selection {
				source: local,
				slot: Slot {
					table: id,
					position,
				},
				value: value.field(position, ty),
				declaration,
			})
		})
	}

	fn callback_slot(
		&mut self,
		id: ObjectId,
		arguments: Vec<Argument>,
		span: SourceSpan,
	) -> Option<(usize, Type)> {
		if let Some(&known) = self.generics.callbacks.get(&id)?.slots.get(&arguments) {
			return known;
		}
		let slot = self.compile_slot(id, &arguments, span);
		let callback = self.generics.callbacks.get_mut(&id)?;
		callback.slots.insert(arguments, slot);
		slot
	}

	fn compile_slot(
		&mut self,
		id: ObjectId,
		arguments: &[Argument],
		span: SourceSpan,
	) -> Option<(usize, Type)> {
		let callback = self.generics.callbacks.get(&id)?;
		let Definition::Function { statement, .. } = callback.formal.definition else {
			return None;
		};
		let context = callback.context.clone();
		let source = callback.source.clone();
		let rehearsing = callback.rehearsing;
		let known = callback.slots.get(arguments).copied().flatten();
		if let Source::Local(body) = source {
			return self.apart(None, |checker| {
				checker.loops.rehearsing = rehearsing.then_some(Rehearsal::Loop);
				checker.local_slot(id, arguments, statement, &body, context, span)
			});
		}
		// A generic function type does not promise a borrow. Its caller
		// must be safe with every conforming implementation, even if the
		// particular argument passed at this call only reads the value.
		if arguments.iter().any(|argument| {
			matches!(argument, Argument::Type(ty) if self.types.ownership(*ty) == Category::Unique)
		}) {
			self.error(
				codes::UNIQUE_COPY,
				"A generic callback may copy this resource. Give the callback a concrete parameter type",
				span,
			);
			return None;
		}
		let ty = self.concrete_function_type(statement)?;
		let Type::Function(expected) = ty else {
			return None;
		};
		if matches!(source, Source::Abstract) {
			let position = self
				.types
				.fields(id)
				.iter()
				.position(|field| field.value_type == ty)
				.unwrap_or_else(|| self.types.callback_slot(id, ty));
			return Some((position, ty));
		}
		let expected = self.types.function(expected).clone();
		let mut captures = Captures::default();
		let value = self.apart(None, |checker| {
			checker.loops.rehearsing = rehearsing.then_some(Rehearsal::Loop);
			let value =
				checker.slot_value(source, context, arguments, &expected, &mut captures, span)?;
			let mut scope = Body::new(ReturnRule::NotWritten);
			checker.typed(&mut scope, value, Wants::Type(ty), false)
		});
		// The signature is enough for the function that receives the table.
		let value = value.map(|value| value.expression);
		self.add_slot(id, known, ty, value, None, captures)
	}

	/// The closure of a slot, whose code is not a local function.
	fn slot_value(
		&mut self,
		source: Source<'tree>,
		context: Context,
		arguments: &[Argument],
		expected: &FunctionType,
		captures: &mut Captures,
		span: SourceSpan,
	) -> Option<Value> {
		let slots = || {
			arguments
				.iter()
				.cloned()
				.map(|value| Some((value, span)))
				.collect::<Vec<_>>()
		};
		match source {
			Source::Abstract | Source::Local(_) => unreachable!("they have a declared signature"),
			Source::Named(template) => self.in_scope(template.scope, |checker| {
				let mut arguments = checker.fixed_slots(template);
				let mut supplied = slots().into_iter();
				for slot in &mut arguments {
					if slot.is_none() {
						*slot = supplied.next()?;
					}
				}
				let key = checker.bind_generic_arguments(template.parameters, arguments, span)?;
				let Instance::Function(index) = checker.specialize(template, key)? else {
					return None;
				};
				checker.function_value(FunctionId(index as u32), span)
			}),
			Source::Forward(local, upstream) => self.in_context(context, |checker| {
				let mut selected = checker.select_instance(local, upstream, slots(), span)?;
				if selected.declaration.is_some() {
					// The body that forwards the function finds its own local.
					captures.instances.push((local, selected.slot));
					selected.value.expression.kind = ExpressionKind::Local(local);
				} else {
					captures.reads.push(local);
				}
				checker.public_selection(selected)
			}),
			Source::Lambda { index, body } => self.in_context(context, |checker| {
				let parameters = syntax::function_generics(checker.tree, index);
				if !parameters.is_empty() {
					checker.bind_generic_arguments(parameters, slots(), span)?;
				}
				checker.lambda_slot(&body, index, expected, captures)
			}),
		}
	}

	/// Only the end of its receiver tells whether the closure of a lambda is stored, so note
	/// what it changes.
	fn lambda_slot(
		&mut self,
		body: &Body<'tree>,
		index: usize,
		expected: &FunctionType,
		captures: &mut Captures,
	) -> Option<Value> {
		let mut writes = None;
		let value = captures.check(body, |scope| {
			scope.access.captures.borrowed = Some(index);
			let declaration = &mut LocalDeclaration::default();
			let value = self.with_declaration(scope, index, Some(expected), None, declaration)?;
			if let ExpressionKind::Closure(function, _) = value.expression.kind {
				let changes = scope.access.captures.called(&value.expression);
				writes = Some((function, changes));
			}
			Some(value)
		});
		captures.writes = writes;
		value
	}

	/// Adds a closure to the table, or replaces the one that an earlier pass left there.
	fn add_slot(
		&mut self,
		id: ObjectId,
		known: Option<(usize, Type)>,
		ty: Type,
		value: Option<Expression>,
		declaration: Option<LocalFunction>,
		mut captures: Captures,
	) -> Option<(usize, Type)> {
		let callback = self.generics.callbacks.get_mut(&id)?;
		let entry = Entry {
			value,
			writes: captures.writes.take(),
			instances: std::mem::take(&mut captures.instances),
			declaration,
		};
		callback.captures.add(captures);
		if let Some((position, _)) = known {
			callback.entries[position] = entry;
			return known;
		}
		callback.entries.push(entry);
		Some((self.types.callback_slot(id, ty), ty))
	}
}
