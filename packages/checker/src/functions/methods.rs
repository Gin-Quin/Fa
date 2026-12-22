//! Methods are functions declared inside a type. The declaration supplies
//! their scope and the first parameter of an instance method.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ExpressionKind, FunctionId, Type};
use crate::codes;
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::{Effects, Value, Wants, Way};

use super::arguments::Supplied;

/// A method can belong to a union itself or to the object it carries.
pub(crate) struct Method {
	pub function: FunctionId,
	payload: Option<Type>,
}

impl Method {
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
				self.declare_function(name, is_predicate, member, Some(owner));
			}
		}
	}

	pub fn owned_function(&self, owner: usize, name: &str) -> Option<FunctionId> {
		self.functions
			.iter()
			.position(|entry| entry.owner == Some(owner) && entry.name == name)
			.map(|position| FunctionId(position as u32))
	}

	pub fn method_id(&self, ty: Type, name: &str) -> Option<FunctionId> {
		let owner_type = match ty {
			Type::Object(object) => {
				return self.owned_function(self.types.object_owner(object)?, name);
			}
			Type::Enumeration(id) => Type::Enumeration(self.types.whole_enumeration(id)),
			Type::Union(_) | Type::Tagged(_) => {
				let members = self.types.members(&ty);
				let Type::Tagged(first) = *members.first()? else {
					return None;
				};
				let owner = self.types.tagged(first).union;
				if !members.iter().all(
					|member| matches!(member, Type::Tagged(id) if self.types.tagged(*id).union == owner),
				) {
					return None;
				}
				owner
			}
			_ => return None,
		};
		self.functions
			.iter()
			.position(|entry| {
				entry.name == name
					&& entry
						.owner
						.is_some_and(|owner| self.declared_types[owner].resolved_as(owner_type))
			})
			.map(|position| FunctionId(position as u32))
	}

	pub fn value_method(&self, ty: Type, name: &str) -> Option<Method> {
		if let Some(function) = self.method_id(ty, name) {
			return Some(Method {
				function,
				payload: None,
			});
		}
		let Type::Tagged(id) = ty else { return None };
		let data = Type::Object(self.object_payload(id)?);
		Some(Method {
			function: self.method_id(data, name)?,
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
		let name = owner.map_or(entry.declaration, |owner| self.type_root(owner));
		self.in_declaration(name, |checker| {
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
		self.require_access(entry.owner, entry.name, span)?;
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
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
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
			self.record_call(method.function, span)?;
			let entry = &self.functions[method.function.0 as usize];
			self.require_access(entry.owner, text, span)?;
			let entry = &self.functions[method.function.0 as usize];
			let signature = entry.signature.as_ref()?;
			let mut declared = entry
				.parameters()
				.iter()
				.map(|p| Some((p.name, p.value_type?)))
				.collect::<Option<Vec<_>>>()?
				.into_iter();
			if declared.next().is_none_or(|(name, _)| name != "self")
				|| (!methods.is_empty()
					&& (variadic != signature.variadic
						|| !declared.clone().eq(parameters[1..].iter().copied())))
			{
				self.error(codes::NEEDS_NARROWING, format!("The parameters of `{text}` on {} differ from the other alternatives. Narrow the receiver before the call", self.describe(member)), name.span());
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
			methods.push((member, method));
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
			&methods
				.iter()
				.map(|(_, method)| method.function)
				.collect::<Vec<_>>(),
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
		for (member, method) in methods {
			body.facts = before.clone();
			let mut branch = Supplied {
				locals: supplied.locals.clone(),
				statements: Vec::new(),
				effects: Effects::NONE,
			};
			let value = method.receiver(Value::new(ExpressionKind::Local(local), member, span));
			parameters[0].1 =
				self.functions[method.function.0 as usize].parameters()[0].value_type?;
			branch.locals[0] =
				Some(self.bind_argument(body, parameters[0].1, value, &mut branch.statements)?);
			let call = self.complete_call(body, method.function, span, &parameters, branch)?;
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
		let mut selected = None;
		for (member, value) in calls.into_iter().rev() {
			let value = self.record_store(body, value, result)?;
			selected = Some(if let Some(other) = selected {
				let test = self.alternative_test(body, local, member, span)?;
				Value::choice(test, value, other, result, span)
			} else {
				value
			});
		}
		let mut block = selected?.into_block();
		block.block.statements.splice(..0, supplied.statements);
		block.effects = supplied.effects.then(block.effects);
		Some(block.into_value(span))
	}
}
