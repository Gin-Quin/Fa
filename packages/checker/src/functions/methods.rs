//! Methods are functions declared inside a type. The declaration supplies
//! their scope and the first parameter of an instance method.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ExpressionKind, FunctionId, Type};
use crate::codes;
use crate::generics::{Template, Usage};
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::{Effects, Value, Wants, Way};

use super::arguments::Supplied;

#[derive(Clone, Copy)]
pub(crate) struct MethodCall<'a> {
	pub explicit: &'a [usize],
	pub arguments: &'a [usize],
	pub wants: Wants,
	pub span: SourceSpan,
}

enum Target<'tree> {
	Function(FunctionId),
	Generic(Template<'tree>),
}

/// A method can belong to a union itself or to the object it carries.
pub(crate) struct Method<'tree> {
	target: Target<'tree>,
	payload: Option<Type>,
}

impl<'tree> Method<'tree> {
	/// Resolve the arguments for this alternative before comparing its
	/// visible parameters with the other alternatives' parameters.
	pub fn function(
		&self,
		checker: &mut Checker<'tree>,
		body: &Body<'tree>,
		call: MethodCall,
	) -> Option<FunctionId> {
		let MethodCall {
			explicit,
			arguments,
			wants,
			span,
		} = call;
		match self.target {
			Target::Generic(template) => {
				let usage = Usage::Call(body, arguments, 1, wants);
				checker.applied_function(template, explicit, span, usage)
			}
			Target::Function(id) if explicit.is_empty() => Some(id),
			Target::Function(_) => {
				checker.error(
					codes::GENERIC_ARITY,
					"This method takes no generic arguments",
					span,
				);
				None
			}
		}
	}

	/// A required method lists only the visible inputs. The declaration
	/// includes the receiver before those inputs.
	pub fn for_constraint(
		&self,
		checker: &mut Checker<'tree>,
		receiver: Type,
		required: Type,
		span: SourceSpan,
	) -> Option<FunctionId> {
		let template = match self.target {
			Target::Function(id) => return Some(id),
			Target::Generic(template) => template,
		};
		let Type::Function(required) = required else {
			return None;
		};
		let signature = checker.types.function(required);
		let mut parameters = vec![self.payload.unwrap_or(receiver)];
		parameters.extend_from_slice(&signature.parameters);
		let usage = Usage::Callback(&parameters, Some(signature.result));
		checker.applied_function(template, &[], span, usage)
	}

	pub fn receiver(&self, value: Value) -> Value {
		match self.payload {
			Some(data) => value.field(0, data),
			None => value,
		}
	}
}

impl<'tree> Checker<'tree> {
	/// Reserve the same kind of function number as for a top-level declaration.
	pub fn declare_methods(&mut self, owner: usize, value: usize) {
		let members = match syntax::view(self.tree, value) {
			View::Object(members)
			| View::Enumeration(members)
			| View::NamedUnion { members, .. } => members,
			_ => return,
		};
		for &member in members {
			if let View::Function { name, is_predicate } = syntax::view(self.tree, member) {
				if self.text(name) == "destroy" {
					self.declare_destructor(owner, name, member, is_predicate);
				} else {
					self.declare_function(name, is_predicate, member, Some(owner));
				}
			}
		}
	}

	/// A finalizer belongs to the written declaration, including its type
	/// arguments. Reserve it even if no user call ever names this method.
	fn declare_destructor(
		&mut self,
		owner: usize,
		name: fa_parser::Name,
		member: usize,
		predicate: bool,
	) {
		let file = self.tree.source_map.file_index(name.start as usize);
		if !self.modules.is_foreign(file) {
			self.error(
				codes::FOREIGN_DESTRUCTOR,
				"Declare a `destroy` method in a `.foreign.fa` file",
				name.span(),
			);
			return;
		}
		let is_self = |parameter| {
			matches!(
				syntax::parameter(self.tree, parameter),
				syntax::Parameter::Untyped(name) if self.text(name) == "self"
			)
		};
		let valid = !predicate
			&& syntax::function_generics(self.tree, member).is_empty()
			&& syntax::specialized_signature(self.tree, member).is_ok_and(|signature| {
				matches!(signature.parameters, &[parameter] if is_self(parameter))
					&& signature.errors.is_none()
					&& signature.requirements.is_empty()
			});
		if !valid {
			self.bad_destructor(name.span());
			return;
		}
		if self.owned_function(owner, "destroy").is_some() {
			self.error(
				codes::DECLARED_TWICE,
				"This type already has a `destroy` method",
				name.span(),
			);
			return;
		}
		let id = FunctionId(self.functions.len() as u32);
		self.reserve_function(name, false, member, Some(owner));
		self.types.declare_destructor(owner, id);
	}

	pub(super) fn bad_destructor(&mut self, span: SourceSpan) {
		self.error(
			codes::DESTRUCTOR_SIGNATURE,
			"Write `function destroy = (self) => { … }`. It takes only `self`, returns `Void` and cannot throw",
			span,
		);
	}

	pub fn owned_function(&self, owner: usize, name: &str) -> Option<FunctionId> {
		self.functions
			.iter()
			.position(|entry| entry.owner == Some(owner) && entry.name == name)
			.map(|position| FunctionId(position as u32))
	}

	pub fn method_id(&self, ty: Type, name: &str) -> Option<FunctionId> {
		self.owned_function(self.method_owner_for(ty)?, name)
	}

	pub fn method_owner_for(&self, ty: Type) -> Option<usize> {
		let owner_type = match ty {
			Type::Object(object) => return self.types.object_owner(object),
			Type::Enumeration(id) => Type::Enumeration(self.types.whole_enumeration(id)),
			Type::Union(_) | Type::Tagged(_) => self.types.union_owner(ty)?,
			_ => return None,
		};
		self.nominal_owner(owner_type)
	}

	pub fn value_method(&self, ty: Type, name: &str) -> Option<Method<'tree>> {
		let lookup = |ty| {
			self.generic_method(ty, name)
				.map(Target::Generic)
				.or_else(|| self.method_id(ty, name).map(Target::Function))
		};
		if let Some(target) = lookup(ty) {
			return Some(Method {
				target,
				payload: None,
			});
		}
		let Type::Tagged(id) = ty else { return None };
		let data = Type::Object(self.types.object_payload(id)?);
		Some(Method {
			target: lookup(data)?,
			payload: Some(data),
		})
	}

	pub(super) fn in_function<T>(
		&mut self,
		function: usize,
		check: impl FnOnce(&mut Self) -> T,
	) -> T {
		let entry = &self.functions[function];
		let owner = entry.owner;
		self.in_scope(entry.scope, |checker| {
			checker.method_owner = owner;
			checker.activate_function(function, owner);
			check(checker)
		})
	}

	pub fn user_call(
		&mut self,
		body: &mut Body<'tree>,
		function: FunctionId,
		receiver: Option<Value>,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let entry = &self.functions[function.0 as usize];
		if entry.owner.is_some() {
			self.require_access(entry.owner, entry.name, span)?;
		}
		let callee = self.record_call(function, span)?;
		let entry = &self.functions[function.0 as usize];
		if receiver.is_some()
			&& entry.signature.is_some()
			&& !entry.parameters().first().is_some_and(|p| p.name == "self")
		{
			let name = entry.name;
			self.error(
				codes::UNKNOWN_MEMBER,
				format!("Call `{name}` through its type. It takes no `self`"),
				span,
			);
			return None;
		}
		self.direct_call(body, Some(callee), receiver, arguments, span)
	}
}

impl<'tree> Checker<'tree> {
	/// A common method chooses an implementation at run time, after evaluating
	/// the receiver and the written arguments exactly once.
	pub fn common_call(
		&mut self,
		body: &mut Body<'tree>,
		receiver: Value,
		name: fa_parser::Name,
		call: MethodCall,
	) -> Option<Value> {
		let MethodCall {
			arguments, span, ..
		} = call;
		let ty = receiver.value_type();
		let text = self.text(name);
		let members = self.types.members(&ty).to_vec();
		let mut methods = Vec::new();
		let mut parameters = vec![("self", ty)];
		let mut optional = Vec::new();
		let mut variadic = false;
		for member in members {
			let Some(method) = self.value_method(member, text) else {
				self.error(
					codes::NEEDS_NARROWING,
					format!(
						"{} has no method `{text}`. Narrow the receiver before the call",
						self.describe(member)
					),
					name.span(),
				);
				return None;
			};
			let function = method.function(self, body, call)?;
			self.record_call(function, span)?;
			let entry = &self.functions[function.0 as usize];
			self.require_access(entry.owner, text, span)?;
			let entry = &self.functions[function.0 as usize];
			let signature = entry.signature.as_ref()?;
			let mut declared = entry
				.parameters()
				.iter()
				.map(|p| Some((p.parameter_name(), p.value_type?)))
				.collect::<Option<Vec<_>>>()?
				.into_iter();
			if declared.next().is_none_or(|(name, _)| name != "self")
				|| (!methods.is_empty()
					&& (variadic != signature.variadic
						|| !declared.clone().eq(parameters[1..].iter().copied())))
			{
				let member = self.describe(member);
				self.error(
					codes::NEEDS_NARROWING,
					format!(
						"The parameters of `{text}` on {member} differ from the other alternatives. Narrow the receiver before the call"
					),
					name.span(),
				);
				return None;
			}
			if methods.is_empty() {
				variadic = signature.variadic;
				parameters.extend(declared);
				optional = signature.defaults[1..]
					.iter()
					.map(Option::is_some)
					.collect();
			} else {
				for (allowed, default) in optional.iter_mut().zip(&signature.defaults[1..]) {
					*allowed &= default.is_some();
				}
			}
			methods.push((member, method, function));
		}
		let fixed = parameters.len() - usize::from(variadic);
		let (prefix, tail) = if variadic {
			self.variadic_arguments(arguments, fixed - 1, parameters[fixed].0)?
		} else {
			(arguments, &[][..])
		};
		let positions =
			self.positions(text, span, prefix, &parameters[1..fixed], |i| optional[i])?;
		let supplied = self.bind_supplied(
			body,
			&methods.iter().map(|(_, _, id)| *id).collect::<Vec<_>>(),
			&parameters,
			positions,
			Some(receiver),
			variadic.then_some((tail, span)),
		)?;
		if !supplied.effects.completes {
			return Some(Value::stopped(supplied.statements, supplied.effects, span));
		}
		let local = supplied.locals[0]?;
		let before = body.facts.clone();
		let mut exits = None;
		let mut calls = Vec::new();
		let mut result = None;
		for (member, method, function) in methods {
			body.facts = before.clone();
			let test = self.alternative_test(body, local, member, span)?;
			body.facts = before.outcomes(&test.condition()).0;
			let mut branch = Supplied {
				gathered: supplied.gathered.clone(),
				locals: supplied.locals.clone(),
				statements: Vec::new(),
				effects: Effects::NONE,
			};
			let value = method.receiver(Value::new(ExpressionKind::Local(local), member, span));
			parameters[0].1 = self.functions[function.0 as usize].parameters()[0].value_type?;
			// The method can change its receiver, or return a place inside it.
			branch.locals[0] = Some(self.borrow_argument(body, value, &mut branch.statements)?);
			let call = self.complete_call(body, function, span, &parameters, branch)?;
			body.rejoin(exits);
			exits = Some(body.facts.clone());
			let way = Way::of_value(&call);
			result = Some(match result {
				None => way,
				Some(first) => self.join(first, way, Wants::Any)?,
			});
			calls.push((member, call));
		}
		let result = result?.value_type.unwrap_or(Type::Never);
		// The alternative is known before any of these calls changes it.
		let after = std::mem::replace(&mut body.facts, before);
		let mut block = self
			.select_alternative(body, local, calls, result, span)?
			.into_block();
		body.facts = after;
		block.block.statements.splice(..0, supplied.statements);
		block.effects = supplied.effects.then(block.effects);
		Some(block.into_value(span))
	}
}
