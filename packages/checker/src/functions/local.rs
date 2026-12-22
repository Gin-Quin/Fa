//! A local declaration checks its defaults inside its own environment.
//! Direct calls may omit arguments. A stored reference supplies all of
//! them through a wrapper with the written signature.

use fa_parser::SourceSpan;

use super::DefaultArgument;
use crate::check::{Checker, checked_body};
use crate::checked::{Expression, ExpressionKind, LocalId, Statement, Type};
use crate::contracts::Contract;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax;
use crate::values::{Effects, Value, Wants};

#[derive(Clone)]
pub(crate) struct LocalFunction {
	pub public: Type,
	pub defaults: Vec<Option<DefaultArgument>>,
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
	pub(crate) fn local_reference(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		span: SourceSpan,
	) -> Option<Value> {
		let value = self.local_value(body, local, span)?;
		let Some(declaration) = body
			.local(local)?
			.local_function
			.as_ref()
			.filter(|d| d.has_defaults())
		else {
			return Some(value);
		};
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
		let name = state.name;
		let declaration = state.local_function.clone()?;
		if !declaration.has_defaults()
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
			let value = match index {
				Some(index) => self.value(body, index, Wants::Type(ty))?,
				None => self.variadic_array(body, tail, ty, span)?,
			};
			effects = effects.then(value.effects);
			if !effects.completes {
				statements.push(Statement::Expression(value.expression));
				return Some(Value::stopped(statements, effects, span));
			}
			slots[position] = Some(self.bind_argument(body, ty, value, &mut statements)?);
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
