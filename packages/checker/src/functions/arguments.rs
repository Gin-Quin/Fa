//! Direct calls bind the written arguments in source order. The caller then
//! evaluates omitted defaults in parameter order, before applying the contract.

use fa_parser::SourceSpan;

use crate::check::{Checker, checked_body};
use crate::checked::{Callee, ExpressionKind, Function, FunctionId, LocalId, Statement, Type};
use crate::codes;
use crate::facts::Side;
use crate::intervals::Interval;
use crate::scopes::{Body, OffsetRule, ReturnRule};
use crate::statements;
use crate::syntax;
use crate::values::{CallFact, Effects, Value, Wants};

#[derive(Clone, Copy)]
pub(super) struct DefaultArgument {
	function: FunctionId,
	/// The result in terms of earlier parameters, for the preconditions of the call.
	result: Option<Side>,
}

impl<'tree> Checker<'tree> {
	/// Check once in the declaration's scope. A default is an ordinary function
	/// of the preceding parameters, so neither engine has to bind arguments.
	pub(super) fn default_argument(
		&mut self,
		owner: usize,
		start: &mut Body<'tree>,
		pending: &'tree [usize],
		index: usize,
		result: Type,
	) -> Option<DefaultArgument> {
		let parameter_count = start.locals.len();
		let mut body = start.clone();
		body.return_rule = ReturnRule::FieldDefault;
		body.pending_parameters = pending;
		body.errors = Type::Never;
		if self.functions[owner].is_predicate {
			self.validate_condition(&body, index)?;
			body.offsets = OffsetRule::MustFit;
		}
		let value = self.once(Some(owner), |checker| {
			checker.value(&mut body, index, Wants::Type(result))
		})?;
		for (parameter, read) in start.locals.iter_mut().zip(&mut body.locals) {
			parameter.is_read |= read.is_read;
			read.is_read = true;
		}
		self.report_unused(&body);
		start.errors = self.types.union([start.errors, body.errors]);
		let result = if value.effects.completes {
			result
		} else {
			Type::Never
		};
		let side = Interval::of_type(result).map(|_| value.saved(self, &mut body.facts, result));
		let function = FunctionId((self.functions.len() + self.defaults.len()) as u32);
		self.defaults.push(Function {
			span: self.span(index),
			name: format!("%default{}", self.defaults.len()),
			parameter_count,
			result,
			body: checked_body(body, value.into_block().block)?,
		});
		Some(DefaultArgument {
			function,
			result: side,
		})
	}

	/// The parameter position and value expression of each supplied argument.
	pub(crate) fn positions(
		&mut self,
		name: &str,
		span: SourceSpan,
		arguments: &[usize],
		parameters: &[(&str, Type)],
		has_default: impl Fn(usize) -> bool,
	) -> Option<Vec<(usize, usize)>> {
		let mut provided = vec![false; parameters.len()];
		let mut named = false;
		let mut positions = Vec::with_capacity(arguments.len());
		for (index, &argument) in arguments.iter().enumerate() {
			let (position, value) =
				if let Some((key, value)) = syntax::supplied_argument(self.tree, argument) {
					named = true;
					let text = self.text(key);
					let Some(position) = parameters
						.iter()
						.position(|&(parameter, _)| parameter == text)
					else {
						self.error(
							codes::UNKNOWN_ARGUMENT,
							format!("`{name}` has no parameter named `{text}`"),
							key.span(),
						);
						return None;
					};
					if provided[position] {
						self.error(
							codes::ARGUMENT_GIVEN_TWICE,
							format!("The argument for `{text}` is already given"),
							key.span(),
						);
						return None;
					}
					(position, value)
				} else {
					if named {
						self.error(
							codes::POSITIONAL_AFTER_NAMED,
							"Give positional arguments before named arguments",
							self.span(argument),
						);
						return None;
					}
					if index >= parameters.len() {
						self.argument_count(
							name,
							span,
							arguments,
							parameters.iter().map(|&(name, _)| name),
						)?;
					}
					(index, argument)
				};
			provided[position] = true;
			positions.push((position, value));
		}
		for (position, &(parameter, _)) in parameters.iter().enumerate() {
			if !provided[position] && !has_default(position) {
				self.error(
					codes::MISSING_ARGUMENT,
					format!("`{name}` needs an argument for `{parameter}`: add it to the call"),
					span,
				);
				return None;
			}
		}
		Some(positions)
	}

	pub(super) fn bound_call(
		&mut self,
		body: &mut Body<'tree>,
		function: FunctionId,
		span: SourceSpan,
		arguments: &[usize],
		parameters: &[(&str, Type)],
		defaults: &[Option<DefaultArgument>],
	) -> Option<Value> {
		let name = self.functions[function.0 as usize].name;
		let positions =
			self.positions(name, span, arguments, parameters, |i| defaults[i].is_some())?;
		let mut locals = vec![None; parameters.len()];
		let mut statements = Vec::with_capacity(parameters.len());
		let mut effects = Effects::NONE;
		let mut valid = true;
		for (position, index) in positions {
			let expected = parameters[position].1;
			let Some(value) = self.value(body, index, Wants::Type(expected)) else {
				valid = false;
				continue;
			};
			effects = effects.then(value.effects);
			if !effects.completes {
				statements.push(Statement::Expression(value.expression));
				return valid.then(|| Value::stopped(statements, effects, span));
			}
			locals[position] = Some(self.bind_argument(body, expected, value, &mut statements)?);
		}
		if !valid {
			return None;
		}
		// Every default sees just the preceding parameters, all already bound.
		let mut values: Vec<Value> = Vec::with_capacity(parameters.len());
		let mut sides = Vec::new();
		for (position, &(_, expected)) in parameters.iter().enumerate() {
			let local = match locals[position] {
				Some(local) => local,
				None => {
					let default = defaults[position]?;
					let kind = ExpressionKind::Call {
						callee: Callee::Function(default.function),
						arguments: values
							.iter()
							.map(|value| value.expression.clone())
							.collect(),
					};
					let helper = &self.defaults[default.function.0 as usize - self.functions.len()];
					if helper.result == Type::Never {
						self.call_errors(function, span, body)?;
						body.facts.never_reached();
						let stop = Value::new(kind, Type::Never, span);
						statements.push(Statement::Expression(stop.expression));
						return Some(Value::stopped(
							statements,
							effects.then(Effects::effect(false, false)),
							span,
						));
					}
					let fact = CallFact::Result(default.result.map(|side| side.substitute(&sides)));
					let value = Value::new(kind, expected, span).called(fact, Effects::NONE);
					effects = effects.then(value.effects);
					self.bind_argument(body, expected, value, &mut statements)?
				}
			};
			// Preserve the caller's spelling when a clause refers to this
			// argument after the temporaries have been reordered.
			let value = self.local_value(body, local, body.local(local)?.name_span)?;
			if Interval::of_type(expected).is_some() {
				sides.push(value.saved(self, &mut body.facts, expected));
			}
			values.push(value);
		}
		let (result, fact) = self.function_call(function, span, body, Some(&values))?;
		if result == Type::Never {
			body.facts.never_reached();
		}
		let kind = ExpressionKind::Call {
			callee: Callee::Function(function),
			arguments: values.into_iter().map(|value| value.expression).collect(),
		};
		let mut call = Value::new(kind, result, span).called(fact, effects);
		let mut block = crate::checked::Block {
			statements,
			result: None,
		};
		if result.has_values() {
			block.result = Some(Box::new(call.expression));
		} else {
			block
				.statements
				.push(Statement::Expression(call.expression));
		}
		call.expression = crate::checked::Expression {
			kind: ExpressionKind::Do(block),
			value_type: result,
			span,
		};
		Some(call)
	}

	pub(crate) fn bind_argument(
		&self,
		body: &mut Body<'tree>,
		expected: Type,
		value: Value,
		statements: &mut Vec<Statement>,
	) -> Option<LocalId> {
		let local = body.temporary(value.span(), expected)?;
		let (declaration, _) = statements::initialize(self, body, local, value, None);
		statements.push(declaration);
		Some(local)
	}
}
