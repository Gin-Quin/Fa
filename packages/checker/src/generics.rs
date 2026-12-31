//! Generic declarations live in their defining module. A concrete list of
//! arguments reserves one ordinary type or function before its body is read.
//! Recursive calls find the same declaration, including through an alias.

use std::rc::Rc;

use rustc_hash::FxHashMap as HashMap;

use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{FieldsId, FunctionId, LocalId, ObjectId, Type};
use crate::codes;
use crate::compile_time::Constant;
use crate::identity::identity;
use crate::names::Home;
use crate::scopes::{Body, Site};
use crate::syntax::{self, View};

mod adapters;
mod bounds;
mod callables;
mod constants;
mod constructors;
mod declarations;
mod inference;
mod methods;
mod returned;

pub(crate) use callables::{Instances, Slot};
pub use constructors::MemberInput;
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
	pub scope: usize,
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
pub(crate) enum Argument {
	Type(Type),
	Constant(Rc<Constant>),
	Supplied(usize),
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Bindings(Vec<(Name, Argument)>);

impl Bindings {
	pub(crate) fn types(&self) -> impl Iterator<Item = Type> {
		self.0.iter().filter_map(|(_, argument)| match argument {
			Argument::Type(ty) => Some(*ty),
			_ => None,
		})
	}

	pub(crate) fn with_types(&self, change: impl Fn(Type) -> Type) -> Self {
		let bindings = self.0.iter().map(|(name, argument)| {
			let argument = match argument {
				Argument::Type(ty) => Argument::Type(change(*ty)),
				argument => argument.clone(),
			};
			(*name, argument)
		});
		Self(bindings.collect())
	}
}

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

type Declaration = (Name, Option<usize>, usize);

#[derive(Default)]
pub struct Generics<'tree> {
	candidates: Vec<adapters::Candidate>,
	adapters: HashMap<Name, adapters::Adapter<'tree>>,
	first_steps: HashMap<usize, FunctionId>,
	returned: HashMap<usize, returned::Returned<'tree>>,
	instances: HashMap<(Declaration, Vec<Argument>), Instance>,
	bindings: HashMap<Instance, Bindings>,
	pub active: Bindings,
	pub(crate) effect_instances: HashMap<(FunctionId, Vec<(usize, Type)>), FunctionId>,
	pub(crate) type_calls: Vec<usize>,
	callbacks: HashMap<ObjectId, callables::Callback<'tree>>,
	pub(crate) probing: bool,
	/// The first error of the last argument whose type a probe could not find.
	pub(crate) refusal: Option<(&'static str, String, SourceSpan)>,
	probes: HashMap<(Option<usize>, Site), Option<Type>>,
	abstract_parameters: HashMap<Type, Name>,
	keys: HashMap<(FieldsId, u128), usize>,
	/// The application of the program that led to the code being checked in the library.
	pub(crate) asked_at: Option<SourceSpan>,
	pending: Vec<Template<'tree>>,
	/// Members wait for validation of their enclosing declaration. Concrete
	/// calls can instantiate the owner at indefinitely many different types.
	members: HashMap<usize, Vec<Template<'tree>>>,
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
			scope: self.modules.current,
			name,
			owner,
			parameters,
			definition,
		};
		self.names.add_template(self.text(name), template);
		if let Some(owner) = owner.and_then(|owner| self.specialized_owner(owner)) {
			self.generics
				.members
				.entry(owner)
				.or_default()
				.push(template);
		} else {
			self.generics.pending.push(template);
		}
		let mut names = Vec::new();
		for &index in parameters {
			let Some((parameter, _, _)) = syntax::generic_parameter(self.tree, index) else {
				self.error(
					codes::GENERIC_KIND,
					"Declare a type parameter or a constant parameter",
					self.span(index),
				);
				continue;
			};
			self.check_binding(parameter);
			let text = self.text(parameter);
			if names.contains(&text) {
				self.error(
					codes::DECLARED_TWICE,
					format!("The generic parameter `{text}` is already declared"),
					parameter.span(),
				);
			}
			names.push(text);
		}
	}

	fn type_parameter(&self, name: Name) -> bool {
		self.text(name).starts_with(char::is_uppercase)
	}

	fn template_named(&self, name: Name) -> Option<Template<'tree>> {
		let home = Home::Scope(self.modules.scope_of(name));
		let template = self.names.template(home, self.text(name))?;
		(template.name == name).then_some(template)
	}

	pub fn generic_predicate(&self, body: &Body, index: usize) -> bool {
		let callee = syntax::application(self.tree, index).map_or(index, |(target, _)| target);
		self.referenced_declaration(Some(body), callee)
			.and_then(|name| self.template_named(name))
			.is_some_and(|template| {
				matches!(
					template.definition,
					Definition::Function {
						is_predicate: true,
						..
					}
				)
			})
	}

	pub fn generic_declaration(&self, name: Name) -> bool {
		self.template_named(name).is_some()
	}

	pub fn generic_at(
		&mut self,
		body: Option<&Body>,
		index: usize,
	) -> Option<(Template<'tree>, Option<&'tree [usize]>)> {
		if !self.names.has_templates() {
			return None;
		}
		let (target, explicit) = syntax::application(self.tree, index)
			.map_or((index, None), |(node, args)| (node, Some(args)));
		if let Some(name) = syntax::identifier(self.tree, target)
			&& !body.is_some_and(|b| b.lookup(self.text(name)).is_some())
			&& let Some(template) = self.lexical_template(self.text(name))
		{
			return Some((template, explicit));
		}
		let template = self
			.referenced_declaration(body, target)
			.and_then(|name| self.template_named(name))
			.or_else(|| self.member_template(body, target))?;
		Some((template, explicit))
	}

	/// What a generic parameter received, unless a declaration further in has its name.
	fn binding(&self, text: &str) -> Option<&Argument> {
		let (name, argument) = self.parameter_named(text)?;
		self.modules.is_around(text, *name).then_some(argument)
	}

	/// The innermost generic parameter with this name.
	fn parameter_named(&self, text: &str) -> Option<&(Name, Argument)> {
		let mut bindings = self.generics.active.0.iter().rev();
		bindings.find(|(name, _)| self.text(*name) == text)
	}

	/// Whether a generic parameter with the name of this local is declared further in.
	pub(crate) fn is_bound_inside(&self, body: &Body, local: LocalId, text: &str) -> bool {
		(self.parameter_named(text).zip(body.local(local)))
			.is_some_and(|((name, _), local)| local.name_span.start < name.span().start)
	}

	pub fn bound_type(&self, text: &str) -> Option<Type> {
		if let Argument::Type(ty) = self.binding(text)? {
			Some(*ty)
		} else {
			None
		}
	}

	pub(crate) fn specialization_name(&self, owner: usize) -> Option<String> {
		let bindings = self.generics.bindings.get(&Instance::Type(owner))?;
		let name = self.text(self.declared_types[owner].name);
		let args = bindings
			.0
			.iter()
			.map(|(_, value)| match value {
				Argument::Type(ty) => self.type_name(*ty),
				Argument::Constant(value) => value.spelling(&self.types),
				Argument::Supplied(i) => self.subject(self.span(*i)).to_string(),
			})
			.collect::<Vec<_>>()
			.join(", ");
		Some(format!("{name}<{args}>"))
	}

	pub fn is_specialization(&self, owner: usize) -> bool {
		self.generics.bindings.contains_key(&Instance::Type(owner))
	}

	pub(crate) fn specialized_owner(&self, mut owner: usize) -> Option<usize> {
		while !self.is_specialization(owner) {
			owner = self.declared_types[owner].parent?;
		}
		Some(owner)
	}

	pub fn activate_type(&mut self, owner: usize) {
		if let Some(owner) = self.specialized_owner(owner) {
			self.generics.active = self.generics.bindings[&Instance::Type(owner)].clone();
		}
	}

	pub(crate) fn inherit_bindings(&mut self, source: usize, target: usize) {
		if let Some(bindings) = self
			.generics
			.bindings
			.get(&Instance::Function(source))
			.cloned()
		{
			self.generics
				.bindings
				.insert(Instance::Function(target), bindings);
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

	/// A local in a type-producing block has the bounds of a value parameter, and holds any
	/// constant. Its caller restores the enclosing bindings.
	pub(crate) fn bind_constant(
		&mut self,
		name: Name,
		value: usize,
		annotation: Option<usize>,
	) -> Option<()> {
		let expected = match annotation {
			Some(bound) => Some(self.written_type(bound, false)?),
			None => None,
		};
		let constant = self.read_constant(name, value, expected)?;
		let mut argument = Argument::Constant(constant);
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
		let asked_at = self.asked_at(span);
		let asked_at = self.generics.asked_at.replace(asked_at);
		let instance = self.nested(span, 1, |checker| {
			let (mut arguments, caller) =
				checker.reflecting(usage.body(), explicit, |checker| {
					let arguments = checker.explicit_arguments(template, explicit, span)?;
					let is_supplied = |slot: &_| matches!(slot, Some((Argument::Supplied(_), _)));
					let caller = arguments
						.iter()
						.any(is_supplied)
						.then(|| Context::capture(checker));
					Some((arguments, caller))
				})?;
			let callbacks = checker.callback_arguments(template, &usage, span)?;
			let partial = matches!(usage, Usage::Partial(..))
				|| matches!(usage, Usage::Reference(_))
					&& checker
						.generics
						.adapters
						.get(&template.name)
						.is_some_and(|adapter| !adapter.bound.is_empty());
			if arguments.iter().any(Option::is_none) {
				let before = checker.depth_errors;
				if !checker.generics.probing {
					checker.generics.refusal = None;
				}
				checker.infer_arguments(template, usage, &mut arguments, span)?;
				if checker.depth_errors != before {
					return None;
				}
			}
			if partial
				&& arguments
					.iter()
					.zip(template.parameters)
					.any(|(slot, &node)| {
						slot.is_none()
							&& syntax::generic_parameter(checker.tree, node)
								.is_some_and(|(_, _, default)| default.is_none())
					}) {
				checker.error(
					codes::GENERIC_STORAGE,
					"A partial application with unbound types needs a named function or a concrete function type",
					span,
				);
				return None;
			}
			checker.in_scope(template.scope, |checker| {
				if let Some(owner) = template.owner {
					checker.type_scope = Some(owner);
					checker.activate_type(owner);
				}
				let mut key =
					checker.bind_from(template.parameters, arguments, span, caller.as_ref())?;
				checker.bind_callbacks(callbacks, &mut key)?;
				checker.specialize(template, key)
			})
		});
		self.generics.asked_at = asked_at;
		instance
	}

	fn bind_generic_arguments(
		&mut self,
		parameters: &[usize],
		arguments: Slots,
		span: SourceSpan,
	) -> Option<Vec<Argument>> {
		self.bind_from(parameters, arguments, span, None)
	}

	fn bind_from(
		&mut self,
		parameters: &[usize],
		arguments: Slots,
		span: SourceSpan,
		caller: Option<&Context>,
	) -> Option<Vec<Argument>> {
		let mut key = Vec::new();
		for (&index, argument) in parameters.iter().zip(arguments) {
			let (name, bound, default) = syntax::generic_parameter(self.tree, index)?;
			let (mut value, at) = match (argument, default) {
				(Some((Argument::Supplied(node), at)), _) => {
					(self.constant_argument(name, node, bound, caller)?, at)
				}
				(Some(pair), _) => pair,
				(None, Some(node)) if !self.type_parameter(name) => (
					self.constant_argument(name, node, bound, None)?,
					self.span(node),
				),
				(None, Some(node)) => (self.read_argument(name, node)?, self.span(node)),
				// The answers can tell it: the check starts again with them.
				_ if self.asks() => return None,
				_ => {
					let message = format!("Supply an argument for `{}`", self.text(name));
					let (code, message, span) = (self.generics.refusal.take()).unwrap_or((
						codes::GENERIC_MISSING,
						message,
						span,
					));
					self.error(code, message, span);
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

	fn specialize(
		&mut self,
		template: Template<'tree>,
		arguments: Vec<Argument>,
	) -> Option<Instance> {
		let key = ((template.name, template.owner, template.scope), arguments);
		let has_fields = matches!(template.definition, Definition::Type { value } if matches!(
			syntax::view(self.tree, value),
			syntax::View::Object(_) | syntax::View::NamedUnion { .. }
		));
		let known = self.generics.instances.get(&key).copied();
		let is_other_instance = |&position: &usize| {
			let open = &self.declared_types[position];
			(open.name, open.parent, open.scope) == key.0 && known != Some(Instance::Type(position))
		};
		if has_fields && self.open_types.iter().any(is_other_instance) {
			self.error(
				codes::INFINITE_TYPE,
				"A recursive type must use the same generic arguments on each recursive edge",
				template.name.span(),
			);
			return None;
		}
		if known.is_some() {
			return known;
		}
		// A type counts its depth during resolution, after reserving its
		// members. A new function enters its declaration and body now, and takes the
		// stack of three levels.
		if !template.is_function() {
			return Some(self.instantiate(template, key));
		}
		// Two endless instances in each body would fill the levels above the limit.
		if self.depth_errors > 0 {
			return None;
		}
		self.nested(template.name.span(), 3, |checker| {
			if let Some(adapter) = checker.generics.adapters.get(&template.name).cloned() {
				return checker.instantiate_adapter(adapter, key);
			}
			Some(checker.instantiate(template, key))
		})
	}

	/// The function of the library for these arguments.
	pub(crate) fn library_instance(
		&mut self,
		template: Template<'tree>,
		arguments: Vec<Argument>,
		span: SourceSpan,
	) -> Option<FunctionId> {
		let asked_at = self.asked_at(span);
		let asked_at = self.generics.asked_at.replace(asked_at);
		let instance = self.in_scope(template.scope, |checker| {
			let names = template.parameters.iter();
			let names = names.filter_map(|&index| syntax::generic_parameter(checker.tree, index));
			let bound = names.map(|(name, ..)| name).zip(arguments.iter().cloned());
			checker.generics.active.0.extend(bound);
			match checker.specialize(template, arguments)? {
				Instance::Function(position) => Some(FunctionId(position as u32)),
				Instance::Type(_) => None,
			}
		});
		self.generics.asked_at = asked_at;
		instance
	}

	/// The place in the program of what the library asks at this one.
	pub(crate) fn asked_at(&self, span: SourceSpan) -> SourceSpan {
		let asked_at = self.generics.asked_at;
		let file = self.tree.source_map.file_index(span.start);
		asked_at
			.filter(|_| self.modules.is_library(file))
			.unwrap_or(span)
	}

	fn arguments_identity<'a>(&self, arguments: impl IntoIterator<Item = &'a Argument>) -> u64 {
		let arguments = arguments.into_iter().map(|argument| match argument {
			Argument::Type(ty) => self.types.identity(*ty),
			Argument::Constant(value) => value.identity(&self.types),
			Argument::Supplied(index) => identity(self.place(*index)),
		});
		identity(arguments.collect::<Vec<_>>())
	}

	fn instantiate(
		&mut self,
		template: Template<'tree>,
		key: (Declaration, Vec<Argument>),
	) -> Instance {
		let Template {
			name,
			owner,
			definition,
			..
		} = template;
		let arguments = self.arguments_identity(&key.1);
		let instance = match definition {
			Definition::Type { value } => {
				let position = self.declared_types.len();
				self.push_type(name, value, owner, arguments);
				Instance::Type(position)
			}
			Definition::Function {
				statement,
				is_predicate,
			} => {
				let position = self.functions.len();
				if !is_predicate
					&& owner.is_some()
					&& template.parameters.is_empty()
					&& key.1.is_empty()
				{
					self.register_returned_parameter(name, statement, owner);
				}
				self.reserve_function(name, is_predicate, statement, owner, arguments);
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
				// A signature that the compiler writes says all that a caller needs, and the body calls
				// the functions of the types inside.
				let is_derived = checker.modules.derived_scope() == Some(template.scope);
				if !is_derived || checker.functions[position].infers {
					checker.check_function(position);
				}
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
		let mut values = self.fixed_slots(template);
		if explicit.is_empty() {
			return Some(values);
		}
		let available: Vec<_> = values
			.iter()
			.enumerate()
			.filter_map(|(i, slot)| slot.is_none().then_some(i))
			.collect();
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
				None => (available.get(i).copied().unwrap_or(values.len()), node),
			};
			if i >= values.len() || values[i].is_some() {
				let text = self.text(template.name);
				self.error(
					codes::GENERIC_ARITY,
					format!(
						"`{text}` takes {} generic arguments, each once",
						available.len()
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
			// A parameter may stand for the result of a function. Its uses
			// still have to reject Void wherever a value is stored.
			return self.written_type(index, true).map(Argument::Type);
		}
		Some(Argument::Supplied(index))
	}
}
