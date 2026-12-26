//! A factory that only builds a closure has no instructions to execute.
//! Resolve its checked arguments, local aliases and captures to constants.
//! More general compile-time execution belongs to the IR interpreter.

use std::collections::HashMap;

use super::Checker;
use crate::checked::{Block, Callee, Expression, ExpressionKind, LocalId, Statement, Type};
use crate::codes;
use crate::modules::Use;
use crate::scopes::Body;
use crate::values::{Value, Wants};

impl<'tree> Checker<'tree> {
	pub(super) fn factory_value(
		&mut self,
		scope: &mut Body<'tree>,
		expression: usize,
	) -> Option<Value> {
		let value = self.value(scope, expression, Wants::Value)?;
		let span = self.span(expression);
		if !matches!(value.value_type(), Type::Function(_)) {
			self.error(
				codes::TYPE_MISMATCH,
				"This factory must return a function",
				span,
			);
			return None;
		}
		if let Some(function) = self.factory_closure(&value.expression) {
			return Some(Value::new(function.kind, value.value_type(), span));
		}
		self.error(
			codes::DYNAMIC_FUNCTION,
			"This factory needs runtime evaluation. Store its result with `let`",
			span,
		);
		None
	}

	fn factory_closure(&mut self, call: &Expression) -> Option<Expression> {
		let mut locals = HashMap::new();
		let invocation = match &call.kind {
			ExpressionKind::Do(block) | ExpressionKind::Sequence(block) => {
				returned(block, &mut locals)?
			}
			_ => call,
		};
		let ExpressionKind::Call {
			callee: Callee::Function(function),
			arguments,
		} = &invocation.kind
		else {
			return None;
		};
		let mut inputs = arguments
			.iter()
			.enumerate()
			.map(|(i, value)| Some((LocalId(i as u32), resolve(value, &locals)?)))
			.collect::<Option<HashMap<_, _>>>()?;
		let index = function.0 as usize;
		self.nested(call.span, 1, |checker| {
			checker.read_body(index);
			Some(())
		})?;
		let factory = self.functions.get(index)?.checked.as_ref()?;
		let copied = self.tree.source_map.file_index(factory.span.start);
		let how = Use {
			copies: true,
			promises: true,
		};
		(self.modules).note_use(self.modules.file(), copied, how);
		let body = &factory.body;
		if body.errors != Type::Never || !body.modules.is_empty() {
			return None;
		}
		let result = returned(&body.block, &mut inputs)?;
		let closure = resolve(result, &inputs)?;
		matches!(closure.kind, ExpressionKind::Closure(..)).then_some(closure)
	}
}

fn returned<'a>(
	block: &'a Block,
	locals: &mut HashMap<LocalId, Expression>,
) -> Option<&'a Expression> {
	for statement in &block.statements {
		match statement {
			Statement::Declare { local, value } => {
				let value = resolve(value, locals)?;
				locals.insert(*local, value);
			}
			Statement::Return(Some(value)) => return Some(value),
			_ => return None,
		}
	}
	block.result.as_deref()
}

fn resolve(value: &Expression, locals: &HashMap<LocalId, Expression>) -> Option<Expression> {
	use ExpressionKind::*;
	match &value.kind {
		Local(local) => locals.get(local).cloned(),
		Closure(id, inputs) => {
			let captures = inputs
				.iter()
				.map(|input| resolve(input, locals))
				.collect::<Option<_>>()?;
			Some(Expression {
				kind: Closure(*id, captures),
				..value.clone()
			})
		}
		None | Boolean(_) | Integer(_) | BigInt(_) | Float(_) | Flags(_) | String(_) => {
			Some(value.clone())
		}
		_ => Option::None,
	}
}
