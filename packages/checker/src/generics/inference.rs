//! Infer only type parameters. Explicit arguments take priority over the
//! expected type, which takes priority over evidence from actual arguments.
//! The regular call checker subsequently checks and evaluates them in order.

use fa_parser::{Name, SourceSpan};

use super::{Argument, Definition, Instance, MemberInput, Slots, Template};
use crate::callbacks::CallbackUse;
use crate::check::Checker;
use crate::checked::{ArrayStorage, Field, FunctionType, Type};
use crate::codes;
use crate::names::Home;
use crate::scopes::{Body, Rehearsal};
use crate::syntax::{self, Member, Parameter, View};
use crate::values::{Value, Wants};

pub enum Usage<'body, 'tree> {
	Type,
	Literal(&'body Body<'tree>, &'body [usize], Wants),
	Member(
		&'body Body<'tree>,
		Option<usize>,
		MemberInput<'body>,
		Option<Type>,
	),
	Reference(Wants),
	Callback(&'body [Type], Option<Type>),
	/// A composition captures its steps and infers only their inputs.
	Step(&'body [Type]),
	Partial(&'body Body<'tree>, &'body [usize], Wants),
	/// The offset skips a receiver supplied separately from the written arguments.
	Call(&'body Body<'tree>, &'body [usize], usize, Wants),
}

impl<'body, 'tree> Usage<'body, 'tree> {
	pub(super) fn body(&self) -> Option<&'body Body<'tree>> {
		match *self {
			Self::Literal(body, ..)
			| Self::Member(body, ..)
			| Self::Partial(body, ..)
			| Self::Call(body, ..) => Some(body),
			_ => None,
		}
	}
}

struct Inference<'a> {
	names: Vec<Option<&'a str>>,
	fixed: Vec<bool>,
	slots: &'a mut Slots,
}

impl<'tree> Checker<'tree> {
	pub fn applied_object(
		&mut self,
		template: Template<'tree>,
		explicit: &[usize],
		body: &Body<'tree>,
		members: &[usize],
		wants: Wants,
		span: SourceSpan,
	) -> Option<Type> {
		let Instance::Type(index) = self.application(
			template,
			explicit,
			span,
			Usage::Literal(body, members, wants),
		)?
		else {
			return None;
		};
		self.resolved(index, span)
	}

	pub(super) fn infer_arguments(
		&mut self,
		template: Template<'tree>,
		usage: Usage<'_, 'tree>,
		slots: &mut Slots,
		span: SourceSpan,
	) -> Option<()> {
		let names = template
			.parameters
			.iter()
			.map(|&index| {
				let (name, _, _) = syntax::generic_parameter(self.tree, index)?;
				self.type_parameter(name).then(|| self.text(name))
			})
			.collect::<Vec<_>>();
		let mut state = Inference {
			names,
			fixed: slots.iter().map(Option::is_some).collect(),
			slots,
		};
		if state.complete() {
			return Some(());
		}
		match (template.definition, usage) {
			(Definition::Type { value }, Usage::Literal(body, members, wants)) => {
				if let Wants::Type(ty) = wants.value() {
					state.match_type(self, value, ty, span)?;
					state.freeze();
				}
				state.match_fields(self, value, body, members)?;
			}
			(Definition::Type { .. }, Usage::Member(body, payload, input, expected)) => {
				if let Some(owner) = expected.and_then(|ty| self.expected_instance(template, ty))
					&& let Some(bindings) = self.generics.bindings.get(&Instance::Type(owner))
				{
					for (slot, &node) in state.slots.iter_mut().zip(template.parameters) {
						let (name, _, _) = syntax::generic_parameter(self.tree, node)?;
						if let Some((_, value)) = bindings.0.iter().find(|(key, _)| *key == name) {
							slot.get_or_insert_with(|| (value.clone(), span));
						}
					}
					state.freeze();
				}
				if let Some(pattern) = payload
					&& !state.complete()
				{
					match input {
						MemberInput::Arguments([expr]) => {
							if let Some(ty) = self.probe_type(body, *expr) {
								state.match_type(self, pattern, ty, self.span(*expr))?;
							}
						}
						MemberInput::Fields(members) => {
							state.match_fields(self, pattern, body, members)?
						}
						_ => {}
					}
				}
			}
			(Definition::Function { statement, .. }, usage) => {
				let mut signature = self.arrow_signature(statement)?;
				let remaining;
				if let Some(adapter) = self.generics.adapters.get(&template.name) {
					if adapter.composed {
						signature.result_type = None;
						signature.errors = None;
					}
					remaining = self.remaining_inputs(signature.parameters, &adapter.bound);
					signature.parameters = &remaining;
				}
				match usage {
					Usage::Call(body, arguments, offset, wants) => {
						if let (Some(result), Wants::Type(ty)) =
							(signature.result_type, wants.value())
						{
							state.match_type(self, result, ty, span)?;
							state.freeze();
						}
						if state.complete() {
							return Some(());
						}
						let parameters = signature.parameters.get(offset..)?;
						let mut deferred = Vec::new();
						for (i, &argument) in arguments.iter().enumerate() {
							let (parameter, expr) =
								match syntax::supplied_argument(self.tree, argument) {
									Some((name, expr)) => {
										let slot = parameters.iter().copied().find(|&node| {
											matches!(syntax::parameter(self.tree, node),
											Parameter::Typed { name: declared, .. }
											if self.text(name) == self.text(declared))
										});
										(slot, expr)
									}
									None => {
										let slot = parameters.get(i).or_else(|| {
											parameters
												.last()
												.filter(|&&node| syntax::variadic(self.tree, node))
										});
										(slot.copied(), argument)
									}
								};
							let Some(pattern) =
								parameter.and_then(|node| self.parameter_pattern(node))
							else {
								continue;
							};
							if !syntax::function_generics(self.tree, pattern).is_empty() {
								continue;
							}
							let ty = if let Some(spread) = syntax::spread(self.tree, expr) {
								self.probe_type(body, spread)
									.and_then(|ty| self.types.collection_item(ty))
							} else {
								self.probe_type(body, expr)
							};
							if let Some(ty) = ty {
								state.match_type(self, pattern, ty, self.span(expr))?;
							} else if syntax::is_arrow(self.tree, pattern) {
								deferred.push((pattern, expr));
							}
						}
						// A function without a result fits only where the call gives its result as it is.
						let result = signature.result_type;
						let needs_value = result
							.is_some_and(|node| syntax::identifier(self.tree, node).is_none());
						state.infer_callbacks(self, template, body, deferred, needs_value)?;
					}
					Usage::Partial(body, arguments, wants) => {
						let mut bound = Vec::new();
						for &node in arguments {
							let Some((name, _)) = syntax::supplied_argument(self.tree, node) else {
								self.error(
									codes::PARTIAL_NAME,
									"Bind a parameter by name, as in `with (amount = 2)`",
									self.span(node),
								);
								return None;
							};
							if !signature.parameters.iter().any(|&node| {
								matches!(syntax::parameter(self.tree, node), Parameter::Typed { name: parameter, .. } if self.text(parameter) == self.text(name))
							}) {
								self.error(codes::UNKNOWN_ARGUMENT, format!("No remaining parameter is named `{}`", self.text(name)), name.span());
								return None;
							}
							bound.push(name);
						}
						if let Wants::Type(Type::Function(id)) = wants.value() {
							let remaining = self.remaining_inputs(signature.parameters, &bound);
							signature.parameters = &remaining;
							let expected = self.types.function(id).clone();
							state.match_function(self, &signature, &expected, span)?;
						}
						// An expected function type fixes slots before the bound
						// values, so literals can adapt to its input types.
						return self.infer_arguments(
							template,
							Usage::Call(body, arguments, 0, Wants::Value),
							state.slots,
							span,
						);
					}
					Usage::Reference(wants) => {
						if let Wants::Type(Type::Function(id)) = wants.value() {
							let expected = self.types.function(id).clone();
							state.match_function(self, &signature, &expected, span)?;
						}
					}
					Usage::Step(parameters) => {
						state.match_signature(self, &signature, parameters, None, span)?;
					}
					Usage::Callback(parameters, result) => {
						state.match_signature(self, &signature, parameters, result, span)?;
					}
					_ => {}
				}
			}
			_ => {}
		}
		Some(())
	}

	fn parameter_pattern(&self, node: usize) -> Option<usize> {
		match syntax::parameter(self.tree, node) {
			Parameter::Typed {
				type_expression, ..
			}
			| Parameter::Destructured {
				type_expression, ..
			} => Some(type_expression),
			Parameter::Anonymous(index) => Some(index),
			// A function type can write the types of its parameters without names.
			Parameter::Untyped(_) | Parameter::MissingType => {
				Some(syntax::spread(self.tree, node).unwrap_or(node))
			}
			Parameter::Invalid => None,
		}
	}

	/// The speculative expression and its flow facts are discarded. Keep a
	/// short-lived memo for nested applications like id(id(id(value))).
	pub(crate) fn probe_type(&mut self, body: &Body<'tree>, node: usize) -> Option<Type> {
		match syntax::view(self.tree, node) {
			View::Integer(_) => return Some(Type::Integer(self.integer())),
			View::Boolean(_) => return Some(Type::Boolean),
			View::Float(_) => return Some(Type::Float),
			View::String(_) => return Some(Type::String),
			View::List([]) | View::None => return None,
			_ => {}
		}
		self.probe(node, false, |checker| {
			checker.value(&mut body.clone(), node, Wants::Value)
		})
	}

	fn probe(
		&mut self,
		node: usize,
		contextual: bool,
		check: impl FnOnce(&mut Self) -> Option<Value>,
	) -> Option<Type> {
		let key = (self.caller, (self.context_identity(), node));
		// A callback may now have input types that were missing on a previous probe.
		if let Some(&answer) = self.generics.probes.get(&key)
			&& (!contextual || answer.is_some())
		{
			return answer;
		}
		let nested = std::mem::replace(&mut self.generics.probing, true);
		let loops = std::mem::take(&mut self.loops);
		self.loops.rehearsing = Some(Rehearsal::Loop);
		let argument = self.span(node);
		let is_there = |span: SourceSpan| argument.start <= span.start && span.end <= argument.end;
		// The first error of the outermost argument explains why it has no type. Another probe of
		// the same code replaces its error.
		let before = self.generics.refusal.take();
		let before = before.filter(|(_, _, span)| nested && !is_there(*span));
		let ty = check(self).map(|value| value.value_type());
		(self.generics.refusal).take_if(|(_, _, span)| ty.is_some() || !is_there(*span));
		if before.is_some() {
			self.generics.refusal = before;
		}
		self.loops = loops;
		self.generics.probing = nested;
		if nested {
			self.generics.probes.insert(key, ty);
		} else {
			self.generics.probes.clear();
		}
		ty
	}
}

impl Inference<'_> {
	fn match_fields<'tree>(
		&mut self,
		checker: &mut Checker<'tree>,
		value: usize,
		body: &Body<'tree>,
		members: &[usize],
	) -> Option<()> {
		if !self.complete()
			&& let View::Object(fields) = syntax::view(checker.tree, value)
		{
			for &member in members {
				let Member::Field {
					name,
					value: Some(expr),
					..
				} = syntax::member(checker.tree, member)
				else {
					continue;
				};
				let field =
					fields
						.iter()
						.find_map(|&node| match syntax::member(checker.tree, node) {
							Member::Field {
								name: field,
								type_expression,
								..
							} if checker.text(field) == checker.text(name) => type_expression,
							_ => None,
						});
				if let Some(field) = field
					&& let Some(ty) = checker.probe_type(body, expr)
				{
					self.match_type(checker, field, ty, checker.span(expr))?;
				}
			}
		}
		Some(())
	}

	/// A callback can need type arguments learned from later arguments, even
	/// from another callback. Each successful probe retires one expression.
	fn infer_callbacks<'tree>(
		&mut self,
		checker: &mut Checker<'tree>,
		template: Template<'tree>,
		body: &Body<'tree>,
		mut pending: Vec<(usize, usize)>,
		needs_value: bool,
	) -> Option<()> {
		pending.retain(|&(pattern, _)| self.callback_can_infer(checker, pattern));
		while !pending.is_empty() {
			let count = pending.len();
			let mut next = Vec::new();
			for (pattern, expr) in pending {
				if !self.callback_can_infer(checker, pattern) {
					continue;
				}
				let ty = checker.probe(expr, true, |checker| {
					let parameters = self.callback_inputs(checker, template, pattern)?;
					let is_owned = |&position: &usize| checker.types.takes(parameters[position]);
					let owned: Vec<_> = (0..parameters.len()).filter(is_owned).collect();
					let signature = syntax::plain_signature(checker.tree, pattern)?;
					let usage = CallbackUse {
						owned: &owned,
						is_async: signature.is_async,
						is_probe: true,
						needs_value,
						..CallbackUse::borrowing(parameters, None)
					};
					checker.callback(&mut body.clone(), None, expr, usage)
				});
				if let Some(ty) = ty {
					self.match_type(checker, pattern, ty, checker.span(expr))?;
				} else {
					next.push((pattern, expr));
				}
			}
			if next.len() == count {
				break;
			}
			pending = next;
		}
		Some(())
	}

	/// A deferred callback gets its input types from already-inferred slots, so
	/// it can only bind or conflict on parameters named in its result or errors.
	fn callback_can_infer(&self, checker: &Checker, pattern: usize) -> bool {
		let Some(signature) = syntax::plain_signature(checker.tree, pattern) else {
			return true;
		};
		let mentions_unfixed = |node| {
			syntax::identifiers(checker.tree, node).iter().any(|&used| {
				let text = checker.text(used);
				self.names
					.iter()
					.zip(&self.fixed)
					.any(|(&slot, &fixed)| !fixed && slot == Some(text))
			})
		};
		signature.result_type.is_some_and(mentions_unfixed)
			|| signature.errors.is_some_and(mentions_unfixed)
	}

	/// Read only the input types in the declaration's scope. The body of
	/// the supplied lambda is checked in its own scope, with these inputs.
	fn callback_inputs<'tree>(
		&self,
		checker: &mut Checker<'tree>,
		template: Template<'tree>,
		pattern: usize,
	) -> Option<Vec<Type>> {
		let signature = syntax::plain_signature(checker.tree, pattern)?;
		checker.in_scope(template.scope, |checker| {
			if let Some(owner) = template.owner {
				checker.type_scope = Some(owner);
				checker.activate_type(owner);
			}
			for (&parameter, slot) in template.parameters.iter().zip(self.slots.iter()) {
				if let Some((value, _)) = slot {
					let (name, _, _) = syntax::generic_parameter(checker.tree, parameter)?;
					checker.generics.active.0.push((name, value.clone()));
				}
			}
			signature
				.parameters
				.iter()
				.map(|&node| {
					let pattern = checker.parameter_pattern(node)?;
					checker.written_type(pattern, false)
				})
				.collect()
		})
	}

	fn complete(&self) -> bool {
		self.fixed
			.iter()
			.zip(&self.names)
			.all(|(&fixed, name)| fixed || name.is_none())
	}

	fn freeze(&mut self) {
		for (fixed, slot) in self.fixed.iter_mut().zip(self.slots.iter()) {
			*fixed = slot.is_some();
		}
	}

	fn record(
		&mut self,
		checker: &mut Checker,
		name: Name,
		ty: Type,
		span: SourceSpan,
	) -> Option<()> {
		let text = checker.text(name);
		let Some(i) = self.names.iter().position(|&slot| slot == Some(text)) else {
			return Some(());
		};
		if self.fixed[i] || ty == Type::Never || checker.types.needs_item_type(ty) {
			return Some(());
		}
		if let Some((Argument::Type(previous), _)) = self.slots[i]
			&& previous != ty
			&& previous != Type::Never
		{
			checker.error(
				codes::GENERIC_CONFLICT,
				format!(
					"`{text}` cannot be both {} and {}. Supply a common type",
					checker.type_name(previous),
					checker.type_name(ty)
				),
				span,
			);
			return None;
		}
		self.slots[i] = Some((Argument::Type(ty), span));
		Some(())
	}

	fn match_function(
		&mut self,
		checker: &mut Checker,
		signature: &syntax::Signature,
		function: &FunctionType,
		span: SourceSpan,
	) -> Option<()> {
		self.match_signature(
			checker,
			signature,
			&function.parameters,
			Some(function.result),
			span,
		)?;
		match signature
			.errors
			.map(|errors| (syntax::view(checker.tree, errors), errors))
		{
			// Another function can still give errors to the same parameter.
			Some((View::Name(name), _)) if function.errors == Type::Never => {
				let text = Some(checker.text(name));
				if let Some(slot) = self.names.iter().position(|&slot| slot == text) {
					self.slots[slot].get_or_insert((Argument::Type(Type::Never), span));
				}
			}
			Some((_, errors)) => self.match_type(checker, errors, function.errors, span)?,
			None => {}
		}
		Some(())
	}

	fn match_signature(
		&mut self,
		checker: &mut Checker,
		signature: &syntax::Signature,
		parameters: &[Type],
		result: Option<Type>,
		span: SourceSpan,
	) -> Option<()> {
		for (&node, &ty) in signature.parameters.iter().zip(parameters) {
			if let Some(pattern) = checker.parameter_pattern(node) {
				self.match_type(checker, pattern, ty, span)?;
			}
		}
		if let (Some(pattern), Some(ty)) = (signature.result_type, result) {
			self.match_type(checker, pattern, ty, span)?;
		}
		Some(())
	}

	fn match_type(
		&mut self,
		checker: &mut Checker,
		pattern: usize,
		ty: Type,
		span: SourceSpan,
	) -> Option<()> {
		checker.nested(span, 1, |checker| {
			match syntax::view(checker.tree, pattern) {
				View::Name(name) => return self.record(checker, name, ty, span),
				View::Optional(inner) => return self.match_optional(checker, inner, ty, span),
				View::Object(members) if let Type::Object(object) | Type::Cell(object) = ty => {
					for &node in members {
						if let Member::Field {
							name,
							type_expression: Some(inner),
							..
						} = syntax::member(checker.tree, node)
							&& let Some((_, field)) =
								Field::find(checker.types.fields(object), checker.text(name))
						{
							self.match_type(checker, inner, field.value_type, span)?;
						}
					}
				}
				_ if syntax::is_arrow(checker.tree, pattern) => {
					if let Type::Function(id) = ty
						&& let Some(signature) = syntax::plain_signature(checker.tree, pattern)
					{
						let function = checker.types.function(id).clone();
						self.match_function(checker, &signature, &function, span)?;
					}
				}
				_ if let Type::Task(id) = ty
					&& let Some((results, errors)) = syntax::task_type(checker.tree, pattern) =>
				{
					let task = checker.types.task(id);
					if let [result] = *results {
						self.match_type(checker, result, task.result, span)?;
					}
					if let Some(errors) = errors {
						self.match_type(checker, errors, task.errors, span)?;
					}
				}
				View::Access(_) if let Some(owner) = checker.method_owner_for(ty) => {
					self.match_instance(checker, pattern, owner, span)?;
				}
				_ if let Some((target, args)) = syntax::application(checker.tree, pattern) => {
					let name = syntax::identifier(checker.tree, target)
						.map_or("", |name| checker.text(name));
					match (name, args, ty) {
						("Optional", [inner], _) => {
							self.match_optional(checker, *inner, ty, span)?
						}
						("Tuple", _, Type::Object(id)) if checker.types.is_tuple(id) => {
							for (i, &arg) in args.iter().enumerate() {
								if let Some(field) = checker.types.fields(id).get(i) {
									self.match_type(checker, arg, field.value_type, span)?;
								}
							}
						}
						(_, [inner, ..], Type::Array(id))
							if ArrayStorage::named(name).is_some() || name == "InlineArray" =>
						{
							self.match_type(checker, *inner, checker.types.item_type(id), span)?;
						}
						(_, [inner], Type::Table(id)) => {
							self.match_type(checker, *inner, checker.types.table_item(id), span)?;
						}
						(_, [key, value], Type::Table(id))
							if let Some((k, v)) = checker.types.map_pair(id) =>
						{
							self.match_type(checker, *key, k, span)?;
							self.match_type(checker, *value, v, span)?;
						}
						_ if let Some(owner) = checker.method_owner_for(ty) => {
							self.match_instance(checker, pattern, owner, span)?;
						}
						_ => {}
					}
				}
				_ => {}
			}
			Some(())
		})
	}

	/// Bind each argument list to its own declaration. The bindings of
	/// Outer<A>.Inner<B> contain A before B even when only Inner<B> is written.
	fn match_instance(
		&mut self,
		checker: &mut Checker,
		mut pattern: usize,
		mut owner: usize,
		span: SourceSpan,
	) -> Option<()> {
		loop {
			let (target, args) =
				syntax::application(checker.tree, pattern).unwrap_or((pattern, &[]));
			let declaration = &checker.declared_types[owner];
			let home = Home::new(declaration.parent, declaration.scope);
			let name = checker.text(declaration.name);
			if !args.is_empty()
				&& let Some(template) = checker.names.template(home, name)
				&& let Some(bindings) = checker
					.generics
					.bindings
					.get(&Instance::Type(owner))
					.cloned()
			{
				for (&arg, &parameter) in args.iter().zip(template.parameters) {
					let (name, _, _) = syntax::generic_parameter(checker.tree, parameter)?;
					if let Some((_, Argument::Type(ty))) =
						bindings.0.iter().find(|(key, _)| *key == name)
					{
						self.match_type(checker, arg, *ty, span)?;
					}
				}
			}
			let View::Access(operands) = syntax::view(checker.tree, target) else {
				break;
			};
			let Some((&first, names)) = operands.split_first() else {
				break;
			};
			if syntax::application(checker.tree, first).is_none() {
				break;
			}
			for _ in names {
				if let Some(parent) = checker.declared_types[owner].parent {
					owner = parent;
				}
			}
			pattern = first;
		}
		Some(())
	}

	fn match_optional(
		&mut self,
		checker: &mut Checker,
		inner: usize,
		ty: Type,
		span: SourceSpan,
	) -> Option<()> {
		let present = checker
			.types
			.members(&ty)
			.iter()
			.copied()
			.filter(|&t| t != Type::None)
			.collect::<Vec<_>>();
		if !present.is_empty() {
			let ty = checker.types.union(present);
			self.match_type(checker, inner, ty, span)?;
		}
		Some(())
	}
}
