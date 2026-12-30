//! An instance of a component is a call. The locals of this function are what the component
//! declares, and its result is what the renderer makes of its tree. Each component also has a
//! function for no renderer, which checks its body.

use std::collections::HashSet;

use fa_parser::{Name, SourceSpan};

use super::{FunctionEntry, ResultState, Signature};
use crate::check::Checker;
use crate::checked::{Callee, ExpressionKind, FunctionId, LocalId, Statement, Type};
use crate::codes;
use crate::components::{Instance, Rendering};
use crate::contracts::Contract;
use crate::identity::identity;
use crate::observers::Derived;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::statements;
use crate::syntax::{self, View};
use crate::tasks::INSTANCE;
use crate::values::{BlockValue, CallFact, Value, Wants};

/// What an instance keeps of the value of a property.
pub(crate) type Kept<'a, 'tree> =
	&'a mut dyn FnMut(&mut Checker<'tree>, &mut Body<'tree>, &Body<'tree>, Value) -> Option<Value>;

impl<'tree> Checker<'tree> {
	/// The function that creates an instance of the component for this renderer.
	pub(crate) fn instance_function(&mut self, instance: Instance) -> usize {
		if let Some(&function) = self.components.functions.get(&instance) {
			return function;
		}
		let declared = &self.declared_types[instance.component];
		let (name, scope, value) = (declared.name, declared.scope, declared.value());
		let renderer = match instance.rendering {
			Rendering::Checked => None,
			Rendering::Value(renderer) => Some(self.components.renderers[renderer].name),
			Rendering::Display => self.components.display.map(|renderer| renderer.name),
		};
		let arguments = identity(("instance", renderer));
		let function = self.functions.len();
		let entry = self.in_scope(scope, |checker| FunctionEntry {
			name: checker.text(name),
			identity: checker.member_identity(name, None, arguments),
			declaration: name,
			scope,
			owner: None,
			is_predicate: false,
			signature: None,
			result: ResultState::Unread(value),
			errors: ResultState::Pending,
			is_inferred: false,
			is_checked: false,
			callees: Vec::new(),
			checked: None,
			file: (checker.modules.declaring_file()).filter(|_| renderer.is_none()),
			infers: true,
			declared_contract: 0,
			warnings: Vec::new(),
			needs_program: false,
			asked_at: None,
		});
		self.functions.push(entry);
		self.components.functions.insert(instance, function);
		self.components.instances.insert(function, instance);
		function
	}

	/// It receives the element, or the number of an instance on the display. What it changes is known
	/// from its body.
	pub(super) fn instance_signature(
		&mut self,
		instance: Instance,
		body: usize,
	) -> Option<(Signature<'tree>, ResultState)> {
		let span = self.declared_types[instance.component].name.span();
		let element = self.resolved(instance.component, span)?;
		let (given, result) = match instance.rendering {
			Rendering::Checked => (element, Type::Void),
			Rendering::Value(renderer) => (element, self.renderer_output(renderer)?),
			Rendering::Display => (Type::Integer(self.integer()), Type::Void),
		};
		let mut start = Body::new(ReturnRule::Component);
		start.is_async = instance.rendering == Rendering::Display;
		let given = (start.declare(INSTANCE, span, LocalKind::Parameter, Some(given))).ok()?;
		let state = &mut start.locals[given.0 as usize];
		state.is_instance = instance.rendering == Rendering::Display;
		state.in_component = !state.is_instance;
		start.mark_read(given);
		start.declared_errors = Some(Type::Never);
		start.access.parameters = 1;
		start.access.infer = true;
		let signature = Signature {
			variadic: false,
			parameter_nodes: &[],
			forward: None,
			outside: None,
			start,
			defaults: vec![None],
			contract: Contract::default(),
			condition: None,
			errors: None,
			body,
		};
		Some((signature, ResultState::Known(result)))
	}

	/// Creates the instance and renders its tree. The locals end with the call.
	pub(super) fn instance_body(
		&mut self,
		body: &mut Body<'tree>,
		instance: Instance,
	) -> Option<BlockValue> {
		let value = self.declared_types[instance.component].value();
		let statements = syntax::component(self.tree, value)?;
		if instance.rendering == Rendering::Checked {
			self.check_property_defaults(instance.component)?;
		}
		let renders = |&&index: &&usize| matches!(syntax::view(self.tree, index), View::Render(_));
		let mut renders = statements.iter().filter(renders);
		let render = renders.next().copied();
		if let Some(&second) = renders.next() {
			let message = "A component has one `render` block";
			self.error(codes::COMPONENT_STATEMENT, message, self.span(second));
			return None;
		}
		let tree = render.map(|render| match syntax::view(self.tree, render) {
			View::Render(tree) => tree,
			_ => unreachable!("the statement is a `render` block"),
		});
		if instance.rendering == Rendering::Display {
			return self.displayed(body, instance.component, statements, tree);
		}
		let Some(tree) = tree else {
			return self.primitive_body(body, instance, statements);
		};
		self.with_declarations(body, statements, |checker, body| {
			let mut block = checker.instance_declarations(body, instance, statements)?;
			let element = checker.element()?;
			// On a display, the tree follows the events.
			checker.events_run(body, &[], checker.span(tree))?;
			let mut tree = checker.tree_value(body, tree, element)?;
			if let Rendering::Value(renderer) = instance.rendering {
				tree = checker.rendered(body, tree, renderer)?;
			}
			let tree = tree.into_block();
			block.effects = block.effects.then(tree.effects);
			block.block.statements.extend(tree.block.statements);
			if let Rendering::Value(_) = instance.rendering {
				block.block.result = tree.block.result;
				block.value_type = tree.value_type;
			} else {
				let result = tree.block.result.into_iter();
				let result = result.map(|value| Statement::Expression(*value));
				block.block.statements.extend(result);
				block.value_type = Type::Void;
			}
			checker.declare_instances(body, &mut block.block.statements)?;
			Some(block)
		})
	}

	/// The one expression of a `render` block.
	fn tree_value(&mut self, body: &mut Body<'tree>, tree: usize, element: Type) -> Option<Value> {
		self.tree_expression(tree)?;
		let block = statements::block(self, body, tree, Wants::Type(element))?;
		Some(block.into_value(self.span(tree)))
	}

	pub(crate) fn tree_expression(&mut self, tree: usize) -> Option<usize> {
		let span = self.span(tree);
		let given = match syntax::view(self.tree, tree) {
			View::Block([only]) => {
				Some(*only).filter(|&only| !syntax::is_statement(self.tree, only))
			}
			View::Block(_) => None,
			_ => Some(tree),
		};
		if given.is_none() {
			let message = "A `render` block holds one expression, the element of the component: declare the values and the functions above it";
			self.error(codes::COMPONENT_STATEMENT, message, span);
		}
		given
	}

	/// The declarations in the order where they run. A function can be named anywhere in the
	/// component, so it is declared just before the first statement that needs it. One that names
	/// what this statement or a later one declares can't be needed yet: its name stands there for
	/// something else.
	fn ordered_declarations(&self, statements: &[usize]) -> Vec<usize> {
		let is_later = |&&index: &&usize| {
			let declares = syntax::block_declaration(self.tree, index).is_some();
			let is_static = matches!(syntax::view(self.tree, index), View::Static { .. });
			self.is_alias(index) || declares && !is_static
		};
		let (mut functions, others): (Vec<_>, Vec<_>) = statements
			.iter()
			.filter(|index| !is_later(index))
			.partition(|&&index| matches!(syntax::view(self.tree, index), View::Function { .. }));
		let mut ordered = Vec::new();
		for (position, &index) in others.iter().enumerate() {
			let undeclared = self.declared_names(&others[position..]);
			for function in self.named_functions(index, &functions) {
				if !functions.contains(&function) {
					continue;
				}
				let mut needed = Vec::new();
				self.functions_before(function, &functions, &mut needed);
				let names = |&index: &usize| syntax::identifiers(self.tree, index);
				let mut names = needed.iter().flat_map(names);
				if !names.any(|name| undeclared.contains(self.text(name))) {
					functions.retain(|function| !needed.contains(function));
					ordered.append(&mut needed);
				}
			}
			ordered.push(index);
		}
		let mut left = Vec::new();
		for &function in &functions {
			self.functions_before(function, &functions, &mut left);
		}
		ordered.append(&mut left);
		ordered
	}

	/// The names of the values that these statements declare.
	pub(crate) fn declared_names(&self, statements: &[usize]) -> HashSet<&'tree str> {
		let names = |&index: &usize| match syntax::view(self.tree, index) {
			View::Property { name, .. }
			| View::Declaration { name, .. }
			| View::Use { name, .. } => vec![name],
			View::Destructuring { pattern, .. } => syntax::binding_names(self.tree, pattern),
			_ => Vec::new(),
		};
		let names = statements.iter().flat_map(names);
		names.map(|name| self.text(name)).collect()
	}

	pub(crate) fn instance_declarations(
		&mut self,
		body: &mut Body<'tree>,
		instance: Instance,
		statements: &'tree [usize],
	) -> Option<BlockValue> {
		let mut block = BlockValue::empty();
		let mut is_valid = true;
		let mut properties = 0;
		let mut mounts = Vec::new();
		for index in self.ordered_declarations(statements) {
			is_valid &= match syntax::view(self.tree, index) {
				View::Render(_) => true,
				View::Static { .. } => {
					self.static_reached(body, index);
					true
				}
				View::Property {
					name, is_mutable, ..
				} => {
					let property = (properties, name);
					properties += 1;
					let declared = match is_mutable {
						true => self.mutable_property(body, instance, property, &mut block),
						false => self
							.property_statement(body, instance, property, &mut |_, _, _, value| {
								Some(value)
							})
							.map(|property| block.push(property)),
					};
					declared.is_some()
				}
				View::Function { .. }
				| View::Declaration { .. }
				| View::Destructuring { .. }
				| View::Use { .. }
				| View::Watch
				| View::Later(..) => statements::run(self, body, index, &mut block),
				View::Mount => {
					mounts.push(index);
					true
				}
				_ => {
					let message = "A component only holds declarations: put this statement in a function, a `watch` block or a `mount` block";
					self.error(codes::COMPONENT_STATEMENT, message, self.span(index));
					false
				}
			};
		}
		for index in mounts {
			if is_valid && instance.rendering == Rendering::Checked {
				self.mount(body, index, &mut block)?;
				continue;
			}
			// The block is code of the component, wherever it runs.
			for name in self.names(index) {
				let used = body.lookup(self.text(name));
				used.into_iter().for_each(|local| body.mark_read(local));
			}
		}
		is_valid.then_some(block)
	}

	/// Runs a `mount` block. Its cleanup function is that of a `watch` block that reads nothing.
	pub(crate) fn mount(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		block: &mut BlockValue,
	) -> Option<()> {
		let span = self.span(index);
		let run = self.block_run(body, index, span, true)?;
		let cleanup = body.temporary(span, run.value_type())?;
		block.push(Statement::Declare {
			local: cleanup,
			value: run.expression,
		});
		let watch = self.written_watch(body, span, &mut |checker, body, outer| {
			let mut cleanup = checker.captured(body, outer, cleanup, span)?;
			cleanup.expression.wrap(ExpressionKind::Copy);
			Some(cleanup.into_block())
		})?;
		block.push(watch);
		Some(())
	}

	/// The functions that this code names.
	fn named_functions(&self, code: usize, functions: &[usize]) -> Vec<usize> {
		let names = syntax::identifiers(self.tree, code).into_iter();
		let named = names.filter_map(|used| {
			let is_named = |&&function: &&usize| {
				matches!(syntax::view(self.tree, function), View::Function { name, .. }
					if self.text(name) == self.text(used))
			};
			functions.iter().find(is_named).copied()
		});
		named.collect()
	}

	/// Adds the functions that this one needs, then itself.
	fn functions_before(&self, function: usize, functions: &[usize], needed: &mut Vec<usize>) {
		let mut path = vec![function];
		while let Some(&function) = path.last() {
			let is_new = |other: &usize| !needed.contains(other) && !path.contains(other);
			let mut named = self.named_functions(function, functions).into_iter();
			if let Some(other) = named.find(is_new) {
				path.push(other);
			} else {
				path.pop();
				if !needed.contains(&function) {
					needed.push(function);
				}
			}
		}
	}

	/// A property is a derived value, which the element computes. `kept` gives what the
	/// instance keeps of it, in the code of this value.
	pub(crate) fn property_statement(
		&mut self,
		body: &mut Body<'tree>,
		instance: Instance,
		(position, name): (usize, Name),
		kept: Kept<'_, 'tree>,
	) -> Option<Statement> {
		let (derived, ty) = self.computed_property(body, instance, (position, name), kept)?;
		let local = self.declare(body, name, LocalKind::Derived, Some(ty))?;
		// It is a field of the element too, which the code around the component can read.
		body.mark_read(local);
		Some(self.derive(body, local, derived))
	}

	/// The value of a property, which a derived value can hold.
	pub(crate) fn computed_property(
		&mut self,
		body: &mut Body<'tree>,
		instance: Instance,
		(position, name): (usize, Name),
		kept: Kept<'_, 'tree>,
	) -> Option<(Derived, Type)> {
		let span = name.span();
		let compute = self.written_closure(
			body,
			(ReturnRule::Derived, "property", &[]),
			span,
			&mut |checker, body, outer| {
				let element = checker.given_element(body, outer, instance, span)?;
				let value = checker.element_property(body, element, position)?;
				Some(kept(checker, body, outer, value)?.into_block())
			},
		)?;
		let ExpressionKind::Closure(function, _) = compute.expression.kind else {
			return None;
		};
		let Type::Function(id) = compute.value_type() else {
			return None;
		};
		let ty = self.types.function(id).result;
		let derived = self.derived_property(compute.expression, function, (name, ty));
		Some((derived, ty))
	}

	/// A mutable property, with the function that writes it. With a default, the instance keeps a
	/// value of its own for an element that gives no place.
	pub(crate) fn mutable_property(
		&mut self,
		body: &mut Body<'tree>,
		instance: Instance,
		(position, name): (usize, Name),
		block: &mut BlockValue,
	) -> Option<()> {
		let span = name.span();
		let (setter, ty) = self.setter_of(instance.component, name)?;
		let mut own = None;
		if ty.may_be_none() {
			let given = self.local_value(body, LocalId(0), span)?;
			let element = self.present_element(body, instance, given)?;
			let value = self.element_property(body, element, position)?;
			let (local, declared) = self.own_value(body, value)?;
			block.push(declared);
			own = Some(local);
		}
		let property = self.property_statement(
			body,
			instance,
			(position, name),
			&mut |checker, body, outer, value| {
				let Some(own) = own else {
					return Some(value);
				};
				let element = checker.given_element(body, outer, instance, span)?;
				let has_place = checker.has_place(body, element, setter)?;
				let mut own = checker.captured(body, outer, own, span)?;
				own.expression.wrap(ExpressionKind::Copy);
				let ty = value.value_type();
				Some(Value::choice(has_place, value, own, ty, span))
			},
		)?;
		block.push(property);
		let property = body.lookup(self.text(name))?;
		body.locals[property.0 as usize].kind = LocalKind::Property;
		let setter = self.instance_setter(body, instance, (name, property), own)?;
		block.push(setter);
		Some(())
	}

	/// The element of the instance, in a function that its code writes.
	pub(crate) fn given_element(
		&mut self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
		instance: Instance,
		span: SourceSpan,
	) -> Option<Value> {
		let given = self.captured(body, outer, LocalId(0), span)?;
		self.present_element(body, instance, given)
	}

	/// An instance on the display receives a number, which gives its present element.
	fn present_element(
		&mut self,
		body: &mut Body<'tree>,
		instance: Instance,
		given: Value,
	) -> Option<Value> {
		match instance.rendering {
			Rendering::Display => self.displayed_element(body, instance.component, given),
			_ => Some(given),
		}
	}

	fn element_property(
		&mut self,
		body: &mut Body<'tree>,
		element: Value,
		position: usize,
	) -> Option<Value> {
		let Type::Object(id) = element.value_type() else {
			return None;
		};
		let span = element.span();
		let property = self.field_at(element, id, position, span);
		self.read_property(body, property)
	}

	/// A call that creates an instance and gives what its renderer makes of it. Its handlers and
	/// its `watch` blocks can change what the event handlers can.
	pub(crate) fn instance_call(
		&mut self,
		body: &mut Body<'tree>,
		element: Value,
		component: usize,
		renderer: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let instance = Instance {
			component,
			rendering: Rendering::Value(renderer),
		};
		let function = FunctionId(self.instance_function(instance) as u32);
		let output = self.renderer_output(renderer)?;
		let callee: Callee = self.record_call(function, span)?;
		self.events_run(body, &[], span)?;
		let effects = element.effects;
		let kind = ExpressionKind::Call {
			callee,
			arguments: vec![element.expression],
		};
		let call = Value::new(kind, output, span);
		Some(call.called(CallFact::Result(None), effects))
	}

	/// The function that a file exports, as a value.
	pub(crate) fn exported_function(&mut self, name: Name, span: SourceSpan) -> Option<Value> {
		let scope = self.modules.scope_of(name);
		let home = crate::names::Home::Scope(scope);
		let function = self.names.function(home, self.text(name))?;
		self.value_of_function(FunctionId(function as u32), span)
	}
}
