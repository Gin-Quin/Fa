//! A local declaration checks its defaults inside its own environment.
//! Direct calls may omit arguments. A stored reference supplies all of
//! them through a wrapper with the written signature.

use fa_parser::SourceSpan;

use super::DefaultArgument;
use crate::check::{Checker, checked_body};
use crate::checked::{Expression, ExpressionKind, FunctionId, LocalId, Statement, Type};
use crate::contracts::Contract;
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
		signature.contract = Contract::default();
		for (i, default) in self.defaults.iter().enumerate() {
			if let Some(DefaultArgument::Entry(default)) = default {
				signature.parameters[i] = default.incoming;
			}
		}
		checker.types.function_type(signature)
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
	/// passed by name needs a creation-time snapshot. A recursive edge
	/// without a checked body conservatively counts as storage.
	pub(super) fn supplied_value(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
		functions: &[FunctionId],
		position: usize,
	) -> Option<Value> {
		if self.callback_candidate(body, index) {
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
		let mut value = self.value(body, index, wants)?;
		self.snapshot_argument(body, functions, position, &mut value);
		Some(value)
	}

	pub(super) fn snapshot_argument(
		&self,
		body: &mut Body,
		functions: &[FunctionId],
		position: usize,
		value: &mut Value,
	) {
		for id in functions {
			if let Some(signature) = &self.functions[id.0 as usize].signature {
				signature.contract.snapshot(self, body, position, value);
			}
		}
	}

	pub(super) fn callback_candidate(&self, body: &Body, index: usize) -> bool {
		syntax::lambda(self.tree, index)
			|| matches!(syntax::view(self.tree,index),syntax::View::Name(name)
			if body.lookup(self.text(name)).and_then(|id|body.local(id)).is_some_and(|s|s.direct_function))
	}

	pub(super) fn borrows_argument(&self, function: FunctionId, position: usize) -> bool {
		let entry = &self.functions[function.0 as usize];
		entry
			.signature
			.as_ref()
			.is_some_and(|s| s.forward.is_none())
			&& entry
				.checked
				.as_ref()
				.and_then(|f| f.body.locals.get(position))
				.is_some_and(|parameter| parameter.direct_function)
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
		let direct = borrowed
			&& matches!(&value.expression.kind, ExpressionKind::Closure(_,captures)
				if captures.iter().all(|e|matches!(e.kind,ExpressionKind::Local(_))));
		let local = self.bind_argument(body, ty, value, statements)?;
		body.locals[local.0 as usize].direct_function = direct;
		Some(local)
	}

	fn borrowed_argument(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
	) -> Option<Value> {
		if let syntax::View::Name(name) = syntax::view(self.tree, index)
			&& let Some(local) = body.lookup(self.text(name))
		{
			let value = self.local_reference(body, local, self.span(index))?;
			return self.typed(body, value, wants, false);
		}
		self.value(body, index, wants)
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
		let interface = self.types.function(id).clone();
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
		for (position, index) in positions
			.into_iter()
			.map(|(p, i)| (p, Some(i)))
			.chain(interface.variadic.then_some((fixed, None)))
		{
			let ty = interface.parameters[position];
			let mut value = match index {
				Some(index) if declaration.borrowed.get(position) == Some(&true) => {
					self.borrowed_argument(body, index, Wants::Type(ty))?
				}
				Some(index) => self.value(body, index, Wants::Type(ty))?,
				None => self.array_literal(body, tail, span, Wants::Type(ty))?,
			};
			effects = effects.then(value.effects);
			if !effects.completes {
				statements.push(Statement::Expression(value.expression));
				return Some(Value::stopped(statements, effects, span));
			}
			interface
				.contract
				.snapshot(self, body, position, &mut value);
			slots[position] = Some(self.call_input(
				body,
				ty,
				value,
				&mut statements,
				declaration.borrowed.get(position) == Some(&true),
			)?);
		}
		let mut values = Vec::new();
		for (i, &slot) in slots.iter().enumerate() {
			values.push(if let Some(local) = slot {
				self.local_value(body, local, span)?
			} else {
				// An omitted argument may have any value of its declared type.
				Value::new(ExpressionKind::None, interface.parameters[i], span)
			});
		}
		if interface.errors != Type::Never {
			self.fails(body, interface.errors, Some(name), span)?;
		}
		let mut call = self.invoke(body, &interface, function, values, effects, span)?;
		if let ExpressionKind::IndirectCall { arguments, .. } = &mut call.expression.kind {
			declaration.supply(arguments, |i| slots[i].is_some(), span);
		}
		let mut block = call.into_block();
		block.block.statements.splice(..0, statements);
		Some(block.into_value(span))
	}
}
