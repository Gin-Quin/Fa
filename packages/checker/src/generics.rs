//! Generic declarations live in their defining module. A concrete list of
//! arguments reserves one ordinary type or function before its body is read.
//! Recursive calls find the same declaration, including through an alias.

use std::collections::HashMap;

use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{ExpressionKind, FunctionId, Integer, IntegerBase, Type};
use crate::codes;
use crate::intervals::Interval;
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::{Effects, Value};

mod bounds;
mod callables;
mod declarations;
mod inference;
mod methods;

pub use inference::Usage;

type Slots = Vec<Option<(Argument, SourceSpan)>>;

#[derive(Clone, Copy)]
pub enum Definition {
	Function {
		statement: usize,
		is_predicate: bool,
	},
	Type {
		value: usize,
	},
}

#[derive(Clone, Copy)]
pub struct Template<'tree> {
	pub name: Name,
	pub owner: Option<usize>,
	pub parameters: &'tree [usize],
	pub definition: Definition,
}

impl Template<'_> {
	pub fn is_function(self) -> bool {
		matches!(self.definition, Definition::Function { .. })
	}
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Argument {
	Type(Type),
	Integer(Integer),
	Boolean(bool),
	String(String),
}

#[derive(Clone, Default)]
pub struct Bindings(Vec<(Name, Argument)>);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Instance {
	Type(usize),
	Function(usize),
}

/// A syntax node supplied by a caller keeps its own module and bindings.
#[derive(Clone)]
struct Context {
	bindings: Bindings,
	module: usize,
	method: Option<usize>,
	scope: Option<usize>,
}

impl Context {
	fn capture(checker: &Checker) -> Self {
		Self {
			bindings: checker.generics.active.clone(),
			module: checker.modules.current,
			method: checker.method_owner,
			scope: checker.type_scope,
		}
	}

	fn exchange(&mut self, checker: &mut Checker) {
		std::mem::swap(&mut self.bindings, &mut checker.generics.active);
		std::mem::swap(&mut self.module, &mut checker.modules.current);
		std::mem::swap(&mut self.method, &mut checker.method_owner);
		std::mem::swap(&mut self.scope, &mut checker.type_scope);
	}
}

impl<'tree> Checker<'tree> {
	fn in_context<T>(&mut self, mut context: Context, check: impl FnOnce(&mut Self) -> T) -> T {
		context.exchange(self);
		let result = check(self);
		context.exchange(self);
		result
	}
}

type Declaration = (Name, Option<usize>);

#[derive(Default)]
pub struct Generics<'tree> {
	templates: HashMap<Declaration, Template<'tree>>,
	instances: HashMap<(Declaration, Vec<Argument>), Instance>,
	bindings: HashMap<Instance, Bindings>,
	pub active: Bindings,
	pub(crate) type_calls: Vec<usize>,
	callbacks: HashMap<crate::checked::ObjectId, callables::Callback<'tree>>,
	probing: bool,
	probes: HashMap<(Option<usize>, usize), Option<Type>>,
	abstract_parameters: HashMap<Type, Name>,
	pending: Vec<Template<'tree>>,
}

impl<'tree> Checker<'tree> {
	pub fn register_generic(
		&mut self,
		name: Name,
		owner: Option<usize>,
		parameters: &'tree [usize],
		definition: Definition,
	) {
		let template = Template {
			name,
			owner,
			parameters,
			definition,
		};
		self.generics.templates.insert((name, owner), template);
		self.generics.pending.push(template);
		let mut names = Vec::new();
		for &index in parameters {
			let Some((parameter, bound, _)) = syntax::generic_parameter(self.tree, index) else {
				self.error(
					codes::GENERIC_KIND,
					"Declare a type parameter or a constant parameter",
					self.span(index),
				);
				continue;
			};
			let text = self.text(parameter);
			if names.contains(&text) {
				self.error(
					codes::DECLARED_TWICE,
					format!("The generic parameter `{text}` is already declared"),
					parameter.span(),
				);
			}
			names.push(text);
			if !self.type_parameter(parameter)
				&& let Some(bound) = bound
				&& (syntax::is_arrow(self.tree, bound)
					|| matches!(syntax::view(self.tree,bound),View::Name(name) if matches!(self.text(name),"Float"|"Float32"|"Float64")))
			{
				self.error(
					codes::GENERIC_KIND,
					"A constant parameter needs a type with exact, comparable values",
					self.span(bound),
				);
			}
		}
	}

	fn type_parameter(&self, name: Name) -> bool {
		self.text(name).starts_with(char::is_uppercase)
	}

	pub fn duplicate_generic(&self, text: &str) -> bool {
		self.generics.templates.keys().any(|&(name, owner)| {
			owner.is_none() && self.modules.owns(name) && self.text(name) == text
		})
	}

	pub fn generic_at(
		&mut self,
		body: Option<&Body>,
		index: usize,
	) -> Option<(Template<'tree>, Option<&'tree [usize]>)> {
		if self.generics.templates.is_empty() {
			return None;
		}
		let (target, explicit) = syntax::application(self.tree, index)
			.map_or((index, None), |(node, args)| (node, Some(args)));
		let template = self
			.referenced_declaration(body, target)
			.and_then(|name| self.generics.templates.get(&(name, None)).copied())
			.or_else(|| self.member_template(body, target))?;
		Some((template, explicit))
	}

	fn binding(&self, text: &str) -> Option<&Argument> {
		self.generics
			.active
			.0
			.iter()
			.rev()
			.find(|(name, _)| self.text(*name) == text)
			.map(|(_, value)| value)
	}

	pub fn bound_type(&self, text: &str) -> Option<Type> {
		if let Argument::Type(ty) = self.binding(text)? {
			Some(*ty)
		} else {
			None
		}
	}

	pub fn bound_integer(&self, text: &str) -> Option<Integer> {
		if let Argument::Integer(number) = self.binding(text)? {
			Some(*number)
		} else {
			None
		}
	}

	pub fn bound_value(&self, text: &str, span: SourceSpan) -> Option<Value> {
		Some(match self.binding(text)? {
			Argument::Integer(number) => {
				Value::integer(*number, Type::Integer(self.integer()), span)
			}
			Argument::Boolean(value) => Value::boolean(*value, span),
			Argument::String(value) => {
				Value::new(ExpressionKind::String(value.clone()), Type::String, span)
					.with(Some(Interval::units(value)), Effects::NONE)
			}
			Argument::Type(_) => return None,
		})
	}

	pub fn is_specialization(&self, owner: usize) -> bool {
		self.generics.bindings.contains_key(&Instance::Type(owner))
	}

	pub fn activate_type(&mut self, mut owner: usize) {
		loop {
			if let Some(bindings) = self.generics.bindings.get(&Instance::Type(owner)) {
				self.generics.active = bindings.clone();
				break;
			}
			let Some(parent) = self.declared_types[owner].parent else {
				break;
			};
			owner = parent;
		}
	}

	pub fn activate_function(&mut self, function: usize, owner: Option<usize>) {
		if let Some(bindings) = self.generics.bindings.get(&Instance::Function(function)) {
			self.generics.active = bindings.clone();
		} else if let Some(owner) = owner {
			self.activate_type(owner);
		}
	}

	pub fn applied_function(
		&mut self,
		template: Template<'tree>,
		explicit: &[usize],
		span: SourceSpan,
		usage: Usage<'_, 'tree>,
	) -> Option<FunctionId> {
		if template.owner.is_some() {
			self.require_access(template.owner, self.text(template.name), span)?;
		}
		let Instance::Function(index) = self.application(template, explicit, span, usage)? else {
			return None;
		};
		Some(FunctionId(index as u32))
	}

	pub fn applied_type(
		&mut self,
		template: Template<'tree>,
		explicit: &[usize],
		span: SourceSpan,
	) -> Option<Type> {
		if template.is_function() {
			self.error(
				codes::GENERIC_KIND,
				"This function does not name a type",
				span,
			);
			return None;
		}
		let Instance::Type(index) = self.application(template, explicit, span, Usage::Type)? else {
			return None;
		};
		if let Definition::Type { value } = template.definition
			&& !matches!(
				syntax::view(self.tree, value),
				View::Object(_) | View::NamedUnion { .. } | View::Enumeration(_)
			) {
			return self.type_function_result(index, value, span);
		}
		self.resolved(index, span)
	}

	/// A local in a type-producing block uses the same constants and bounds as
	/// a value parameter. Its caller restores the enclosing bindings.
	pub(crate) fn bind_constant(
		&mut self,
		name: Name,
		value: usize,
		annotation: Option<usize>,
	) -> Option<()> {
		let mut argument = self.read_argument(name, value)?;
		if let Some(bound) = annotation {
			self.check_bound(name, &mut argument, bound, name.span())?;
		}
		self.generics.active.0.push((name, argument));
		Some(())
	}

	fn application(
		&mut self,
		template: Template<'tree>,
		explicit: &[usize],
		span: SourceSpan,
		usage: Usage<'_, 'tree>,
	) -> Option<Instance> {
		self.nested(span, 1, |checker| {
			let mut arguments = checker.explicit_arguments(template, explicit, span)?;
			let callbacks = checker.callback_arguments(template, &usage, span)?;
			if arguments.iter().any(Option::is_none) {
				checker.infer_arguments(template, usage, &mut arguments, span)?;
			}
			let root = template
				.owner
				.map_or(template.name, |owner| checker.type_root(owner));
			checker.in_declaration(root, |checker| {
				if let Some(owner) = template.owner {
					checker.type_scope = Some(owner);
					checker.activate_type(owner);
				}
				let mut key =
					checker.bind_generic_arguments(template.parameters, arguments, span)?;
				checker.bind_callbacks(callbacks, &mut key)?;
				Some(checker.specialize(template, key))
			})
		})
	}

	fn bind_generic_arguments(
		&mut self,
		parameters: &[usize],
		arguments: Slots,
		span: SourceSpan,
	) -> Option<Vec<Argument>> {
		let mut key = Vec::new();
		for (&index, argument) in parameters.iter().zip(arguments) {
			let (name, bound, default) = syntax::generic_parameter(self.tree, index)?;
			let (mut value, at) = match (argument, default) {
				(Some(pair), _) => pair,
				(None, Some(node)) => (self.read_argument(name, node)?, self.span(node)),
				_ => {
					self.error(
						codes::GENERIC_MISSING,
						format!("Supply an argument for `{}`", self.text(name)),
						span,
					);
					return None;
				}
			};
			if let Some(bound) = bound {
				self.check_bound(name, &mut value, bound, at)?;
			}
			key.push(value.clone());
			self.generics.active.0.push((name, value));
		}
		Some(key)
	}

	fn specialize(&mut self, template: Template<'tree>, arguments: Vec<Argument>) -> Instance {
		let Template {
			name,
			owner,
			definition,
			..
		} = template;
		let key = ((name, owner), arguments);
		if let Some(&instance) = self.generics.instances.get(&key) {
			return instance;
		}
		let instance = match definition {
			Definition::Type { value } => {
				let position = self.declared_types.len();
				self.reserve_type(name, value, owner);
				Instance::Type(position)
			}
			Definition::Function {
				statement,
				is_predicate,
			} => {
				let position = self.functions.len();
				self.reserve_function(name, is_predicate, statement, owner);
				Instance::Function(position)
			}
		};
		self.generics.instances.insert(key, instance);
		self.generics
			.bindings
			.insert(instance, self.generics.active.clone());
		self.once(None, |checker| match instance {
			Instance::Type(position) => checker.reserve_members(position),
			Instance::Function(position) => {
				checker.read_function(position);
				checker.check_function(position);
			}
		});
		instance
	}

	fn explicit_arguments(
		&mut self,
		template: Template,
		explicit: &[usize],
		span: SourceSpan,
	) -> Option<Slots> {
		let mut values = vec![None; template.parameters.len()];
		for (i, &node) in explicit.iter().enumerate() {
			let (i, node) = match syntax::supplied_argument(self.tree, node) {
				Some((name, node)) => {
					let position = template.parameters.iter().position(|&p| {
						syntax::generic_parameter(self.tree, p).is_some_and(|(parameter, _, _)| {
							self.text(parameter) == self.text(name)
						})
					});
					(position.unwrap_or(values.len()), node)
				}
				None => (i, node),
			};
			if i >= values.len() || values[i].is_some() {
				let text = self.text(template.name);
				self.error(
					codes::GENERIC_ARITY,
					format!(
						"`{text}` takes {} generic arguments, each once",
						values.len()
					),
					span,
				);
				return None;
			}
			let (name, _, _) = syntax::generic_parameter(self.tree, template.parameters[i])?;
			values[i] = Some((self.read_argument(name, node)?, self.span(node)));
		}
		Some(values)
	}

	fn read_argument(&mut self, name: Name, index: usize) -> Option<Argument> {
		if self.type_parameter(name) {
			return self.written_type(index, false).map(Argument::Type);
		}
		match syntax::view(self.tree, index) {
			View::Name(name) if let Some(value) = self.binding(self.text(name)) => {
				return Some(value.clone());
			}
			View::Boolean(value) => return Some(Argument::Boolean(value)),
			View::String(value) => return Some(Argument::String(value.to_owned())),
			_ => {}
		}
		if let Ok(number) = self.constant_integer(index, IntegerBase::Integer) {
			return Some(Argument::Integer(number));
		}
		self.error(
			codes::GENERIC_CONSTANT,
			format!("`{}` needs a compile-time constant", self.text(name)),
			self.span(index),
		);
		None
	}
}
