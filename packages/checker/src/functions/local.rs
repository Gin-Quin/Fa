//! A local declaration checks its defaults inside its own environment.
//! Direct calls may omit arguments. A stored reference supplies all of
//! them through a wrapper with the written signature.

use fa_parser::SourceSpan;

use super::DefaultArgument;
use crate::check::{Checker, checked_body};
use crate::checked::{
	Expression, ExpressionKind, FunctionId, FunctionType, LocalId, Statement, Type,
};
use crate::codes;
use crate::contracts::Contract;
use crate::generics::Instances;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax;
use crate::values::{Effects, Value, Wants};

#[derive(Clone)]
pub(crate) struct LocalFunction {
	/// A local alias of a module declaration uses its ordinary direct call
	/// binder, which owns its defaults and tracks borrowed parameters.
	pub alias: Option<crate::checked::FunctionId>,
	pub public: Type,
	pub defaults: Vec<Option<DefaultArgument>>,
	pub borrowed: Vec<bool>,
	/// While its own body is checked, a callback is known to be borrowed only
	/// when a recursive call forwards the parameter in its own position.
	pub unfinished: bool,
	/// The function again, for callbacks that change what it lends them.
	pub instances: Option<Instances>,
}

impl LocalFunction {
	fn has_defaults(&self) -> bool {
		self.defaults.iter().any(Option::is_some)
	}

	pub(super) fn implementation_type(&self, checker: &mut Checker) -> Type {
		let Type::Function(id) = self.public else {
			return self.public;
		};
		if !self.has_defaults() {
			return self.public;
		}
		let mut signature = checker.types.function(id).clone();
		signature.contract = Contract {
			access: signature.contract.access,
			..Contract::default()
		};
		for (i, default) in self.defaults.iter().enumerate() {
			if let Some(DefaultArgument::Entry(default)) = default {
				signature.parameters[i] = default.incoming;
			}
		}
		checker.types.function_type(signature)
	}

	fn borrows(
		&self,
		checker: &Checker,
		body: &Body,
		function: &Expression,
		(position, argument): (usize, Option<usize>),
	) -> bool {
		if self.borrowed.get(position) != Some(&true) {
			return false;
		}
		!self.unfinished
			|| matches!(function.kind, ExpressionKind::Local(local)
				if body.local(local).is_some_and(|state| state.capture_from.is_none()))
				&& argument.is_some_and(|argument| {
					matches!(syntax::view(checker.tree, argument), syntax::View::Name(name)
						if body.lookup(checker.text(name)) == Some(LocalId(position as u32)))
				})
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
		functions: &[FunctionId],
		position: usize,
	) -> Option<Value> {
		if matches!(wants, Wants::Type(Type::Function(_))) || self.callback_candidate(body, index) {
			self.nested(self.span(index), 1, |checker| {
				for function in functions {
					checker.check_function(function.0 as usize);
				}
				Some(())
			})?;
			if functions
				.iter()
				.all(|&id| self.borrows_argument(id, position))
			{
				return self.borrowed_argument(body, index, wants);
			}
		}
		if functions.iter().any(|id| {
			self.functions[id.0 as usize]
				.signature
				.as_ref()
				.is_some_and(|s| s.contract.access.dependent(position).is_some())
		}) {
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
		let direct = borrowed && value.expression.is_direct_closure();
		let ty = if borrowed && matches!(value.value_type(), Type::Function(_)) {
			value.value_type()
		} else {
			ty
		};
		let local = self.bind_argument(body, ty, value, statements)?;
		body.locals[local.0 as usize].direct_function = direct;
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

	fn borrowed_argument(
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
			if changes || forwards {
				target = Wants::Type(self.types.function_type(signature));
			}
		}
		self.typed(body, value, target, false)
	}

	/// A call has the changes its callback makes to a module. To change what the
	/// function lends, the callback needs an instance with this parameter type.
	fn add_callback_changes(
		&mut self,
		interface: &mut FunctionType,
		position: usize,
		callback: &Value,
	) -> Option<Type> {
		let (Type::Function(expected), Type::Function(actual)) =
			(interface.parameters[position], callback.value_type())
		else {
			return None;
		};
		let declared = &self.types.function(expected).contract.access;
		let actual = &self.types.function(actual).contract.access;
		if interface.contract.access.include_shared(declared, actual) {
			return None;
		}
		let mut signature = self.types.function(expected).clone();
		signature.contract.access.include_changes(actual);
		Some(self.types.function_type(signature))
	}

	/// A module function is checked again for the effects of a callback. A local function
	/// needs its environment too, which only the body that declares it can give.
	fn callback_instance_of(
		&mut self,
		body: &mut Body<'tree>,
		function: &Expression,
		declaration: &LocalFunction,
		interface: FunctionType,
		span: SourceSpan,
	) -> Option<(Value, LocalFunction)> {
		if let ExpressionKind::Local(local) = function.kind
			&& body.local(local)?.capture_from.is_none()
			&& let Some(instances) = &declaration.instances
		{
			return self.local_instance(body, instances, interface, function.span);
		}
		self.error(
			codes::MUTATION_NOT_DECLARED,
			"This callback changes its parameter. Declare it with `mutates` in the callback type of the local function",
			span,
		);
		None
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
		let Some(declaration) = body.local(local)?.local_function.as_ref() else {
			return Some(value);
		};
		self.public_local_reference(value, declaration)
	}

	pub(crate) fn public_local_reference(
		&mut self,
		value: Value,
		declaration: &LocalFunction,
	) -> Option<Value> {
		if !declaration.has_defaults() {
			return Some(value);
		}
		let span = value.span();
		let Type::Function(id) = declaration.public else {
			return None;
		};
		let interface = self.types.function(id);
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
		let Type::Function(id) = declaration.public else {
			return None;
		};
		let mut specialized = None;
		let mut interface = self.types.function(id).clone();
		let fixed = interface.parameters.len() - usize::from(interface.variadic);
		let names: Vec<_> = interface
			.parameters
			.iter()
			.enumerate()
			.map(|(i, &ty)| {
				let name = interface
					.names
					.get(i)
					.filter(|n| !n.is_empty())
					.map_or("", |&n| self.text(n));
				(name, ty)
			})
			.collect();
		let (prefix, tail) = if interface.variadic {
			self.variadic_arguments(arguments, fixed, names[fixed].0)?
		} else {
			(arguments, &[][..])
		};
		let positions = self.positions(name, span, prefix, &names[..fixed], |i| {
			declaration.defaults.get(i).is_some_and(Option::is_some)
		})?;
		let mut slots = vec![None; interface.parameters.len()];
		let mut statements = Vec::new();
		let mut effects = Effects::NONE;
		let mut held = Vec::new();
		for (position, index) in positions
			.into_iter()
			.map(|(p, i)| (p, Some(i)))
			.chain(interface.variadic.then_some((fixed, None)))
		{
			let ty = interface.parameters[position];
			let borrowed = declaration.borrows(self, body, &function.expression, (position, index));
			let value = self.after_arguments(body, &held, |checker, body| match index {
				Some(index) if borrowed => checker.borrowed_argument(body, index, Wants::Type(ty)),
				Some(index) => checker.value(body, index, Wants::Type(ty)),
				None => checker.array_literal(body, tail, span, Wants::Type(ty)),
			})?;
			effects = effects.then(value.effects);
			if !effects.completes {
				statements.push(Statement::Expression(value.expression));
				return Some(Value::stopped(statements, effects, span));
			}
			if borrowed
				&& let Some(ty) = self.add_callback_changes(&mut interface, position, &value)
			{
				let (wanted, _) = specialized
					.get_or_insert_with(|| (self.types.function(id).clone(), value.span()));
				wanted.parameters[position] = ty;
			}
			if !self.loaded(value.value_type()) {
				held.push(value.expression.clone());
			}
			self.check_borrowed_input(body, &value);
			let borrows =
				self.lends_place(&value) || interface.contract.access.borrows(position, &value);
			slots[position] = Some(if borrows {
				self.borrow_argument(body, value, &mut statements)?
			} else {
				self.call_input(body, ty, value, &mut statements, borrowed)?
			});
		}
		let instance;
		let (function, declaration) = if let Some((wanted, at)) = specialized {
			let (value, found) =
				self.callback_instance_of(body, &function.expression, declaration, wanted, at)?;
			let Type::Function(id) = found.public else {
				return None;
			};
			interface = self.types.function(id).clone();
			instance = found;
			(value, &instance)
		} else {
			(function, declaration)
		};
		let mut values = Vec::new();
		for (i, &slot) in slots.iter().enumerate() {
			values.push(if let Some(local) = slot {
				self.local_value(body, local, body.local(local)?.name_span)?
			} else {
				// An omitted argument may have any value of its declared type.
				Value::new(ExpressionKind::None, interface.parameters[i], span)
			});
		}
		let mut call = self.invoke(
			body,
			&interface,
			(function, Some(name)),
			values,
			effects,
			span,
		)?;
		if let ExpressionKind::IndirectCall { arguments, .. } = &mut call.expression.kind {
			declaration.supply(arguments, |i| slots[i].is_some(), span);
		}
		let mut block = call.into_block();
		block.block.statements.splice(..0, statements);
		Some(block.into_value(span))
	}
}
