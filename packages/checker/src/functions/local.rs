//! A local function runs a default that names no place inside its own
//! environment. Direct calls may omit arguments. A stored reference
//! supplies all of them through a wrapper with the written signature.

use fa_parser::SourceSpan;

use super::DefaultArgument;
use super::arguments::{CallTarget, Supplied, give_constants};
use crate::access::Write;
use crate::check::{Checker, checked_body};
use crate::checked::{
	Expression, ExpressionKind, FunctionId, FunctionType, FunctionTypeId, LocalId, Statement, Type,
};
use crate::contracts::Contract;
use crate::generics::Instances;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax;
use crate::values::{Effects, Value, Wants};

#[derive(Clone)]
pub(crate) struct LocalFunction {
	/// A local alias of a module declaration uses its ordinary direct call
	/// binder, which owns its defaults and tracks borrowed parameters.
	pub alias: Option<FunctionId>,
	pub public: Type,
	pub defaults: Vec<Option<DefaultArgument>>,
	pub borrowed: Vec<bool>,
	/// What a call changes around the declaration.
	pub writes: Vec<Write>,
	/// The places around the declaration that its observers follow.
	pub followed: Vec<LocalId>,
	/// The places that its elements can change.
	pub given: Vec<LocalId>,
	/// Its code, once it is checked.
	pub code: Option<FunctionId>,
	/// The function again, for callbacks that change what it lends them.
	pub instances: Option<Instances>,
}

/// A local function while its code is checked, once or more.
#[derive(Default)]
pub(crate) struct LocalDeclaration {
	/// Known before the function, since its own code can need an instance.
	pub instances: Option<Instances>,
	pub function: Option<LocalFunction>,
	/// Check the closure for the default of this parameter, in place of the function.
	pub default: Option<usize>,
	/// A `watch` statement of the top level or of a component: no code follows its end without
	/// seeing what its cleanup function changes.
	pub ends_seen: bool,
	/// The expression that an element gives to a property, or the default of this one.
	pub property: Option<PropertyCode>,
}

/// What the code of a property does with its expression.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PropertyCode {
	Computes,
	/// The expression is a place, which receives the parameter.
	Writes,
}

impl LocalFunction {
	/// A function held as a value.
	pub(crate) fn held(body: &Body, value: &Expression, alias: Option<FunctionId>) -> Self {
		Self {
			alias,
			public: value.value_type,
			defaults: Vec::new(),
			borrowed: Vec::new(),
			writes: body.access.captures.called(value),
			followed: Vec::new(),
			given: Vec::new(),
			code: match value.kind {
				ExpressionKind::Closure(code, _) => Some(code),
				_ => None,
			},
			instances: None,
		}
	}

	/// The signature that the declaration writes.
	pub(super) fn interface(&self) -> FunctionTypeId {
		let Type::Function(id) = self.public else {
			unreachable!("a function declaration holds a function")
		};
		id
	}

	/// Whether it only calls or lends this callback. A function held as a value can store it.
	pub(super) fn borrows(&self, position: usize) -> bool {
		self.borrowed.get(position) == Some(&true)
	}

	fn has_defaults(&self) -> bool {
		self.defaults.iter().any(Option::is_some)
	}

	/// Whether the function itself runs a default, for an input that it receives as absent.
	fn runs_defaults(&self) -> bool {
		(self.defaults.iter()).any(|default| matches!(default, Some(DefaultArgument::Entry(_))))
	}

	pub(super) fn implementation_type(&self, checker: &mut Checker) -> Type {
		if !self.runs_defaults() {
			return self.public;
		}
		let mut signature = checker.types.function(self.interface()).clone();
		signature.contract = Contract {
			access: signature.contract.access,
			..Contract::default()
		};
		for (i, default) in self.defaults.iter().enumerate() {
			if let Some(DefaultArgument::Entry(default)) = default {
				signature.parameters[i] = default.incoming;
			}
		}
		checker.add_signature(signature)
	}

	fn supply(
		&self,
		arguments: &mut [Expression],
		supplied: impl Fn(usize) -> bool,
		span: SourceSpan,
	) {
		for (i, default) in self.defaults.iter().enumerate() {
			if let Some(DefaultArgument::Entry(default)) = default {
				let missing = Value::new(ExpressionKind::None, Type::None, span).expression;
				let value = std::mem::replace(&mut arguments[i], missing);
				if supplied(i) {
					arguments[i] = default.supply(value);
				}
			}
		}
	}
}

impl<'tree> Checker<'tree> {
	/// Check the receiver of a callback before deciding if a function
	/// passed by name needs a creation-time snapshot. On recursive edges
	/// `resolve_callbacks` checks the unfinished receiver at the end.
	pub(super) fn supplied_value(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
		target: CallTarget,
		position: usize,
	) -> Option<Value> {
		if matches!(wants, Wants::Type(ty) if self.types.is_callback(ty))
			|| self.callback_candidate(body, index)
		{
			self.nested(self.span(index), 1, |checker| {
				if let CallTarget::Functions(functions) = target {
					for function in functions {
						checker.check_function(function.0 as usize);
					}
				}
				Some(())
			})?;
			if self.borrows_callback(target, position) {
				return self.borrowed_argument(body, index, wants);
			}
		}
		if self.declares(target, |access| access.dependent(position).is_some()) {
			self.reference_argument(body, index, wants)
		} else {
			self.value(body, index, wants)
		}
	}

	pub(super) fn callback_candidate(&self, body: &Body, index: usize) -> bool {
		if syntax::lambda(self.tree, index) {
			return true;
		}
		let syntax::View::Name(name) = syntax::view(self.tree, index) else {
			return false;
		};
		let local = body.lookup(self.text(name)).and_then(|id| body.local(id));
		local.is_some_and(|state| state.direct_function)
	}

	/// A borrowed callback can read changes made by later arguments. A
	/// name needs no temporary and a lambda can be built at invocation.
	pub(super) fn call_input(
		&self,
		body: &mut Body<'tree>,
		ty: Type,
		value: Value,
		statements: &mut Vec<Statement>,
		borrowed: bool,
	) -> Option<LocalId> {
		if borrowed
			&& let ExpressionKind::Local(local) = value.expression.kind
			&& body.local(local)?.direct_function
		{
			return Some(local);
		}
		let closure = Some(&value.expression).filter(|value| borrowed && value.is_lent_closure());
		let closure = closure.cloned();
		let ty = if borrowed && matches!(value.value_type(), Type::Function(_)) {
			value.value_type()
		} else {
			ty
		};
		let local = self.bind_argument(body, ty, value, statements)?;
		body.locals[local.0 as usize].direct_function = closure.is_some();
		body.closures
			.extend(closure.map(|closure| (local, closure)));
		Some(local)
	}

	/// The call that receives this argument runs it before it returns.
	pub(crate) fn lending<T>(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		check: impl FnOnce(&mut Self, &mut Body<'tree>) -> T,
	) -> T {
		let previous = body.access.captures.borrowed.replace(index);
		let value = check(self, body);
		body.access.captures.borrowed = previous;
		value
	}

	pub(crate) fn borrowed_argument(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
	) -> Option<Value> {
		let value = if let syntax::View::Name(name) = syntax::view(self.tree, index)
			&& self.callback_at(body, index).is_none()
			&& let Some(local) = body.lookup(self.text(name))
		{
			self.local_reference(body, local, self.span(index))?
		} else {
			self.lending(body, index, |checker, body| {
				checker.nested(checker.span(index), 1, |checker| {
					checker.expression(body, index, wants)
				})
			})?
		};
		self.lent_callback(body, value, wants)
	}

	/// A callback that the call only runs or lends can do more than its parameter declares.
	pub(super) fn lent_callback(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		wants: Wants,
	) -> Option<Value> {
		let value = if let Wants::Type(Type::Function(expected)) = wants
			&& self.types.function(expected).requirements().is_empty()
		{
			self.bind_callback_requirements(body, value)?
		} else {
			value
		};
		let mut target = wants;
		if let (Type::Function(source), Wants::Type(Type::Function(expected))) =
			(value.value_type(), wants)
		{
			let mut signature = self.types.function(expected).clone();
			let actual = self.types.function(source);
			let changes = signature
				.contract
				.access
				.include_changes(&actual.contract.access);
			let forwards = actual.errors != Type::Never && signature.errors == Type::Never;
			if forwards {
				signature.errors = actual.errors;
			}
			let lends = actual.is_lent && !signature.is_lent;
			signature.is_lent |= lends;
			if changes || forwards || lends {
				target = Wants::Type(self.add_signature(signature));
			}
		}
		self.typed(body, value, target, false)
	}

	/// The function that runs with these callbacks, and what the call does. It is checked again
	/// for a callback that changes what the function lends it. A change that a callback makes to
	/// a module is a change of the call.
	pub(super) fn with_callbacks(
		&mut self,
		body: &mut Body<'tree>,
		(function, declaration): (&Value, &LocalFunction),
		types: &[(usize, Type)],
	) -> Option<(Value, LocalFunction, FunctionType)> {
		let mut interface = self.types.function(declaration.interface()).clone();
		let mut wanted = interface.clone();
		for &(position, ty) in types {
			let (Type::Function(expected), Type::Function(actual)) =
				(interface.parameters[position], ty)
			else {
				continue;
			};
			if !declaration.borrows(position) {
				continue;
			}
			let mut signature = self.types.function(expected).clone();
			let actual = &self.types.function(actual).contract.access;
			let access = &mut interface.contract.access;
			if !access.include_shared(&signature.contract.access, actual) {
				signature.contract.access.include_changes(actual);
				wanted.parameters[position] = self.add_signature(signature);
			}
		}
		if wanted.parameters == interface.parameters {
			return Some((function.clone(), declaration.clone(), interface));
		}
		let instances = (declaration.instances.as_ref())
			.expect("a function that borrows a callback can be checked again");
		let (function, declaration) =
			self.local_instance(body, instances, Some(wanted), function.span())?;
		self.with_callbacks(body, (&function, &declaration), types)
	}

	/// An error absent from the borrowed callback type belongs to its
	/// caller. Only errors explicitly offered to a receiver can be caught there.
	pub(super) fn forwarded_errors(
		&mut self,
		body: &mut Body<'tree>,
		values: &[Value],
		expected: &[Type],
		span: SourceSpan,
	) -> Option<()> {
		for (value, expected) in values.iter().zip(expected) {
			if let (Type::Function(source), Type::Function(target)) =
				(value.value_type(), *expected)
				&& self.types.function(target).errors == Type::Never
				&& self.types.function(source).errors != Type::Never
			{
				self.fails(
					body,
					self.types.function(source).errors,
					Some("callback"),
					span,
				)?;
			}
		}
		Some(())
	}

	pub(crate) fn local_reference(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		span: SourceSpan,
	) -> Option<Value> {
		let value = self.local_value(body, local, span)?;
		if let Some(declaration) = body.local(local)?.local_function.as_ref() {
			return self.public_local_reference(value, declaration);
		}
		// The function can change what the value is computed from while it runs.
		let is_replaced =
			body.derived.contains_key(&local) && matches!(value.value_type(), Type::Function(_));
		Some(match is_replaced {
			true => value.copied(),
			false => value,
		})
	}

	pub(crate) fn public_local_reference(
		&mut self,
		value: Value,
		declaration: &LocalFunction,
	) -> Option<Value> {
		if !declaration.runs_defaults() {
			return Some(value);
		}
		let span = value.span();
		let interface = self.types.function(declaration.interface());
		let mut wrapper = Body::new(ReturnRule::Written(interface.result));
		wrapper.errors = interface.errors;
		wrapper
			.declare("", span, LocalKind::Parameter, Some(value.value_type()))
			.ok()?;
		let mut arguments = Vec::new();
		for &ty in &interface.parameters {
			let local = wrapper
				.declare("", span, LocalKind::Parameter, Some(ty))
				.ok()?;
			arguments.push(Value::new(ExpressionKind::Local(local), ty, span).expression);
		}
		declaration.supply(&mut arguments, |_| true, span);
		let function = Value::new(ExpressionKind::Local(LocalId(0)), value.value_type(), span);
		let kind = ExpressionKind::IndirectCall {
			callee: Box::new(function.expression),
			arguments,
		};
		let mut result = Value::new(kind, interface.result, span);
		result.effects = Effects::effect(false, interface.result != Type::Never);
		let checked = checked_body(wrapper, result.into_block().block)?;
		let adapter = self.generated_function(
			"supplied",
			span,
			interface.parameters.len() + 1,
			interface.result,
			checked,
		);
		Some(Value::new(
			ExpressionKind::Closure(adapter, vec![value.expression]),
			declaration.public,
			span,
		))
	}

	/// Call a local function with the arguments that these locals hold.
	pub(super) fn invoke_local(
		&mut self,
		body: &mut Body<'tree>,
		(function, declaration, name): (&Value, &LocalFunction, Option<&str>),
		arguments: (&[Option<LocalId>], Option<Value>),
		effects: Effects,
		span: SourceSpan,
	) -> Option<Value> {
		let locals = arguments.0;
		let types = self.bound_types(body, locals);
		let (function, declaration, interface) =
			self.with_callbacks(body, (function, declaration), &types)?;
		let values = self.bound_arguments(body, &interface.parameters, arguments, span)?;
		let mut call = self.invoke(body, &interface, (function, name), values, effects, span)?;
		if let ExpressionKind::IndirectCall { arguments, .. } = &mut call.expression.kind {
			declaration.supply(arguments, |i| locals[i].is_some(), span);
		}
		Some(call)
	}

	pub(super) fn local_call(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let function = self.local_value(body, local, span)?;
		let state = body.local(local)?;
		if let Some(target) = state.local_function.as_ref()?.alias {
			return self.user_call(body, target, None, arguments, span);
		}
		let name = state.name.clone();
		let declaration = state.local_function.clone()?;
		self.call_local_value(body, &name, &declaration, function, arguments, span)
	}

	pub(crate) fn call_local_value(
		&mut self,
		body: &mut Body<'tree>,
		name: &str,
		declaration: &LocalFunction,
		function: Value,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		if !declaration.has_defaults()
			&& !declaration.borrowed.contains(&true)
			&& !arguments
				.iter()
				.any(|&i| syntax::supplied_argument(self.tree, i).is_some())
		{
			return self.indirect_call(body, function, arguments, span);
		}
		let interface = self.types.function(declaration.interface());
		let parameters: Vec<_> = (interface.parameters.iter().enumerate())
			.map(|(i, &ty)| {
				(
					interface.names.get(i).map_or("", |&name| self.text(name)),
					ty,
				)
			})
			.collect();
		let target = CallTarget::Local(&function, declaration);
		let mut supplied =
			self.bind_written(body, target, (name, span), arguments, &parameters, None)?;
		if supplied.effects.completes {
			let defaults = (target, declaration.defaults.as_slice());
			self.bind_defaults(body, defaults, &parameters, &mut supplied, span)?;
		}
		let Supplied {
			gathered,
			locals,
			mut statements,
			effects,
		} = supplied;
		if !effects.completes {
			return Some(Value::stopped(statements, effects, span));
		}
		let function = (&function, declaration, Some(name));
		let call = self.invoke_local(body, function, (&locals, gathered), effects, span)?;
		let mut block = call.into_block();
		block.block.statements.splice(..0, statements.drain(..));
		give_constants(&mut block.block);
		Some(block.into_value(span))
	}
}
