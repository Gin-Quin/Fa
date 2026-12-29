//! An instance of a component is a call. The locals of this function are what the component
//! declares, and its result is what the renderer makes of its tree. Each component also has a
//! function for no renderer, which checks its body.

use std::collections::HashSet;

use fa_parser::{Name, SourceSpan};

use super::{FunctionEntry, ResultState, Signature};
use crate::check::{Checker, checked_body};
use crate::checked::{
	Callee, Expression, ExpressionKind, FunctionId, FunctionType, LocalId, Statement, Type,
};
use crate::codes;
use crate::components::Instance;
use crate::contracts::Contract;
use crate::identity::identity;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::statements;
use crate::syntax::{self, View};
use crate::values::{BlockValue, CallFact, Value, Wants};

impl<'tree> Checker<'tree> {
	/// The function that creates an instance of the component for this renderer.
	pub(crate) fn instance_function(&mut self, instance: Instance) -> usize {
		if let Some(&function) = self.components.functions.get(&instance) {
			return function;
		}
		let declared = &self.declared_types[instance.component];
		let (name, scope, value) = (declared.name, declared.scope, declared.value());
		let renderer = instance.renderer;
		let renderer = renderer.map(|position| self.components.renderers[position].name);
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
		});
		self.functions.push(entry);
		self.components.functions.insert(instance, function);
		self.components.instances.insert(function, instance);
		function
	}

	/// It receives the element. What it changes is known from its body.
	pub(super) fn instance_signature(
		&mut self,
		instance: Instance,
		body: usize,
	) -> Option<(Signature<'tree>, ResultState)> {
		let span = self.declared_types[instance.component].name.span();
		let element = self.resolved(instance.component, span)?;
		let result = match instance.renderer {
			Some(renderer) => self.renderer_output(renderer)?,
			None => Type::Void,
		};
		let mut start = Body::new(ReturnRule::Component);
		start
			.declare("_", span, LocalKind::Parameter, Some(element))
			.ok()?;
		start.declared_errors = Some(Type::Never);
		start.access.parameters = 1;
		start.access.infer = true;
		let signature = Signature {
			variadic: false,
			parameter_nodes: &[],
			forward: None,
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
		if instance.renderer.is_none() {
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
		let Some(render) = render else {
			return self.primitive_body(body, instance, statements);
		};
		self.with_declarations(body, statements, |checker, body| {
			let mut block = checker.instance_declarations(body, statements)?;
			let View::Render(tree) = syntax::view(checker.tree, render) else {
				unreachable!("the statement is a `render` block")
			};
			let element = checker.element()?;
			let mut tree = checker.tree_value(body, tree, element)?;
			if let Some(renderer) = instance.renderer {
				tree = checker.rendered(body, tree, renderer)?;
			}
			let tree = tree.into_block();
			block.effects = block.effects.then(tree.effects);
			block.block.statements.extend(tree.block.statements);
			match instance.renderer {
				Some(_) => block.block.result = tree.block.result,
				None => {
					let result = tree.block.result.into_iter();
					let result = result.map(|value| Statement::Expression(*value));
					block.block.statements.extend(result);
				}
			}
			block.value_type = match instance.renderer {
				Some(_) => tree.value_type,
				None => Type::Void,
			};
			Some(block)
		})
	}

	/// The one expression of a `render` block.
	fn tree_value(&mut self, body: &mut Body<'tree>, tree: usize, element: Type) -> Option<Value> {
		let span = self.span(tree);
		let is_one = match syntax::view(self.tree, tree) {
			View::Block([only]) => !syntax::is_statement(self.tree, *only),
			View::Block(_) => false,
			_ => true,
		};
		if !is_one {
			let message = "A `render` block holds one expression, the element of the component: declare the values and the functions above it";
			self.error(codes::COMPONENT_STATEMENT, message, span);
			return None;
		}
		let block = statements::block(self, body, tree, Wants::Type(element))?;
		Some(block.into_value(span))
	}

	/// The declarations in the order where they run. A function can be named anywhere in the
	/// component, so it is declared just before the first statement that needs it. One that names
	/// what this statement or a later one declares can't be needed yet: its name stands there for
	/// something else.
	fn ordered_declarations(&self, statements: &[usize]) -> Vec<usize> {
		let is_later = |&&index: &&usize| {
			self.is_alias(index) || syntax::block_declaration(self.tree, index).is_some()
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

	fn declared_names(&self, statements: &[usize]) -> HashSet<&'tree str> {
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

	fn instance_declarations(
		&mut self,
		body: &mut Body<'tree>,
		statements: &'tree [usize],
	) -> Option<BlockValue> {
		let mut block = BlockValue::empty();
		let mut is_valid = true;
		let mut properties = 0;
		for index in self.ordered_declarations(statements) {
			is_valid &= match syntax::view(self.tree, index) {
				View::Render(_) => true,
				View::Property { name, .. } => {
					let property = self.property_statement(body, properties, name);
					properties += 1;
					let is_known = property.is_some();
					block.block.statements.extend(property);
					is_known
				}
				View::Function { .. }
				| View::Declaration { .. }
				| View::Destructuring { .. }
				| View::Use { .. }
				| View::Watch
				| View::Later(..) => statements::run(self, body, index, &mut block),
				View::Mount => {
					self.later(syntax::later("a `mount` block", 6), self.span(index));
					false
				}
				_ => {
					let message = "A component only holds declarations: put this statement in a function, a `watch` block or a `mount` block";
					self.error(codes::COMPONENT_STATEMENT, message, self.span(index));
					false
				}
			};
		}
		self.declare_instances(body, &mut block.block.statements)?;
		is_valid.then_some(block)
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

	/// A property is a derived value, which the element computes.
	fn property_statement(
		&mut self,
		body: &mut Body<'tree>,
		position: usize,
		name: Name,
	) -> Option<Statement> {
		let source = LocalId(0);
		let span = name.span();
		let mut compute = Body::new(ReturnRule::Derived);
		let element = self.environment(&mut compute, body, source)?;
		compute.mark_read(element);
		let element = self.local_value(&mut compute, element, span)?;
		let Type::Object(id) = element.value_type() else {
			return None;
		};
		let property = self.field_at(element, id, position, span);
		let value = self.read_property(&mut compute, property)?;
		let ty = value.value_type();
		let checked = checked_body(compute, value.into_block().block)?;
		let function = self.generated_function("property", span, 0, ty, checked);
		let source = Value::new(ExpressionKind::Local(source), Type::Object(id), span);
		let compute = Expression {
			kind: ExpressionKind::Closure(function, vec![source.expression]),
			value_type: self.add_signature(FunctionType::of_block(ty)),
			span,
		};
		let derived = self.derived_property(compute, function, (name, ty));
		let local = self.declare(body, name, LocalKind::Derived, Some(ty))?;
		// It is a field of the element too, which the code around the component can read.
		body.mark_read(local);
		Some(self.derive(body, local, derived))
	}

	/// A call that creates an instance and gives what its renderer makes of it. Its handlers and
	/// its `watch` blocks can change what the event handlers can.
	pub(crate) fn instance_call(
		&mut self,
		body: &mut Body<'tree>,
		element: Value,
		instance: Instance,
		span: SourceSpan,
	) -> Option<Value> {
		let function = FunctionId(self.instance_function(instance) as u32);
		let output = self.renderer_output(instance.renderer?)?;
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
		self.function_value(FunctionId(function as u32), span)
	}
}
