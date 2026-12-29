//! Partial application. Captures follow source order, while the wrapper
//! supplies them to the original function in parameter order.

use fa_parser::{Name, SourceSpan};

use super::DefaultArgument;
use crate::check::{Checker, checked_body};
use crate::checked::{Callee, ExpressionKind, FunctionId, FunctionType, LocalId, Type};
use crate::codes;
use crate::contracts::Contract;
use crate::facts::Side;
use crate::generics::Usage;
use crate::intervals::Interval;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax;
use crate::values::{ConditionOf, Effects, Value, Wants};

pub(crate) struct Partial {
	pub value: Value,
	pub defaults: Vec<Option<DefaultArgument>>,
	pub bound: Vec<Name>,
}

impl Partial {
	fn runtime(value: Value) -> Self {
		Self {
			value,
			defaults: Vec::new(),
			bound: Vec::new(),
		}
	}
}

fn literal(value: &Value) -> bool {
	use ExpressionKind::*;
	match &value.expression.kind {
		Integer(_) | Float(_) | BigInt(_) | Flags(_) | String(_) | Boolean(_) | None => true,
		Closure(_, captures) => captures.is_empty(),
		_ => false,
	}
}

impl<'tree> Checker<'tree> {
	pub(crate) fn partial(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		declared: bool,
		first: Option<FunctionId>,
		wants: Wants,
	) -> Option<Partial> {
		let syntax::View::Partial {
			function,
			arguments,
		} = syntax::view(self.tree, index)
		else {
			return None;
		};
		let span = self.span(index);
		let callee = if let Some(first) = first {
			self.function_value(first, self.span(function))?
		} else if self.callback_at(body, function).is_some() {
			let usage = Usage::Partial(&body.clone(), arguments, wants);
			self.callback_instance(body, function, usage)?
		} else if let Some((template, explicit)) = self.generic_at(Some(body), function)
			&& template.is_function()
		{
			let at = self.span(function);
			let usage = Usage::Partial(body, arguments, wants);
			let id = self.applied_function(template, explicit.unwrap_or_default(), at, usage)?;
			self.function_value(id, at)?
		} else {
			self.value(body, function, Wants::Value)?
		};
		if !callee.effects.completes {
			return Some(Partial::runtime(callee.at(span)));
		}
		let Type::Function(id) = callee.value_type() else {
			self.error(
				codes::NOT_CALLABLE,
				"Only a function has parameters to bind",
				callee.span(),
			);
			return None;
		};
		let source = self.types.function(id).clone();
		let mut effects = callee.effects;
		let mut defaults = Vec::new();
		let mut bound = Vec::new();
		if declared {
			let ExpressionKind::Closure(id, _) = callee.expression.kind else {
				self.error(
					codes::DYNAMIC_FUNCTION,
					"Store this runtime function with `let`",
					span,
				);
				return None;
			};
			if let Some(signature) = self
				.functions
				.get(id.0 as usize)
				.and_then(|entry| entry.signature.as_ref())
			{
				defaults = signature.defaults.clone();
				if let Some(forward) = &signature.forward {
					bound = forward.bound.clone();
				}
			} else {
				self.error(
					codes::DYNAMIC_FUNCTION,
					"This declaration needs a known function",
					span,
				);
				return None;
			}
		}

		let mut values = vec![callee];
		let mut positions = vec![None; source.parameters.len()];
		for &index in arguments {
			let Some((name, index)) = syntax::supplied_argument(self.tree, index) else {
				self.error(
					codes::PARTIAL_NAME,
					"Bind a parameter by name, as in `with (amount = 2)`",
					self.span(index),
				);
				return None;
			};
			let text = self.text(name);
			let Some(position) = source
				.names
				.iter()
				.position(|&n| !n.is_empty() && self.text(n) == text)
			else {
				let code = if bound.iter().any(|&bound| self.text(bound) == text) {
					codes::BOUND_ARGUMENT
				} else {
					codes::UNKNOWN_ARGUMENT
				};
				self.error(
					code,
					format!("No remaining parameter is named `{text}`"),
					name.span(),
				);
				return None;
			};
			if source.variadic && position + 1 == source.parameters.len() {
				self.error(
					codes::NAMED_VARIADIC,
					"A variadic parameter cannot be bound",
					name.span(),
				);
				return None;
			}
			if source.mutates(position) {
				self.error(
					codes::MUTABLE_RECEIVER,
					"A partial application cannot bind a parameter that the function changes. Pass its mutable place at each call",
					name.span(),
				);
				return None;
			}
			if source.contract.access.binds_place(position) {
				self.error(
					codes::WRONG_OWNER,
					"Keep both the reference and its owner as parameters of the function",
					name.span(),
				);
				return None;
			}
			if positions[position].replace(values.len()).is_some() {
				self.error(
					codes::ARGUMENT_GIVEN_TWICE,
					"This argument is already bound",
					name.span(),
				);
				return None;
			}
			let value = self.after_arguments(
				body,
				values.iter().map(|value| &value.expression),
				|checker, body| {
					checker.value(body, index, Wants::Type(source.parameters[position]))
				},
			)?;
			if declared && !literal(&value) {
				self.error(
					codes::DYNAMIC_FUNCTION,
					"Store a function with runtime arguments with `let`",
					value.span(),
				);
				return None;
			}
			effects = effects.then(value.effects);
			values.push(value);
			bound.push(name);
			if !effects.completes {
				let prefix = values.into_iter().map(|value| value.expression);
				return Some(Partial::runtime(Value::stopped_operands(
					prefix, effects, span,
				)));
			}
		}
		let (contract, _) = self.partial_contract(body, &source, &positions, &values, span)?;
		let defaults = self.remaining_defaults(&source, &positions, &values, &defaults, span)?;
		let mut wrapper = Body::new(ReturnRule::Written(source.result));
		wrapper.errors = source.errors;
		wrapper.access.interface = contract.access.bound(&[], &[], values.len());
		for captured in &values {
			wrapper
				.declare("", span, LocalKind::Parameter, Some(captured.value_type()))
				.ok()?;
		}
		let mut remaining = Vec::new();
		let mut names = Vec::new();
		let mut inputs = Vec::new();
		for (i, &ty) in source.parameters.iter().enumerate() {
			let id = if let Some(position) = positions[i] {
				LocalId(position as u32)
			} else {
				remaining.push(ty);
				names.push(source.names.get(i).copied().unwrap_or_default());
				wrapper
					.declare("", span, LocalKind::Parameter, Some(ty))
					.ok()?
			};
			inputs.push(self.local_value(&mut wrapper, id, span)?);
		}
		wrapper.is_async = source.is_async;
		let callee = self.local_value(&mut wrapper, LocalId(0), span)?;
		self.wrapper_requirements(&mut wrapper, &contract.access, span)?;
		self.supply_requirements(&mut wrapper, &contract.access, &mut inputs, span)?;
		let call = callee.invoke_callback(
			inputs,
			source.parameters.len() + source.requirements().len(),
			source.result,
			span,
		);
		let call = self.awaited(call);
		self.wrapper_result(&mut wrapper, span)?;
		let call = self.returned_call(&mut wrapper, &source.contract.access, call)?;
		let checked = checked_body(wrapper, call.into_block().block)?;
		let id = self.generated_function(
			"partial",
			span,
			values.len() + remaining.len(),
			source.result,
			checked,
		);
		let ty = self.add_signature(FunctionType {
			is_async: source.is_async,
			prints_arguments: false,
			is_lent: false,
			variadic: source.variadic,
			names,
			parameters: remaining,
			contract,
			result: source.result,
			errors: source.errors,
		});
		let captures = values.into_iter().map(|value| value.expression).collect();
		let value = Value::new(ExpressionKind::Closure(id, captures), ty, span).with(None, effects);
		Some(Partial {
			value,
			defaults,
			bound,
		})
	}

	/// A bound-only obligation belongs to the binding site. A residual
	/// clause can name remaining inputs or literal values, never a capture.
	fn partial_contract(
		&mut self,
		body: &mut Body<'tree>,
		source: &FunctionType,
		positions: &[Option<usize>],
		values: &[Value],
		span: SourceSpan,
	) -> Option<(Contract, Vec<Side>)> {
		let mut signature = Body::new(ReturnRule::NotWritten);
		let mut remaining = Vec::new();
		let mut hidden = Vec::new();
		let mut sides = Vec::new();
		let mut inputs = Vec::new();
		for (i, &ty) in source.parameters.iter().enumerate() {
			let Some(range) = Interval::tracked(ty) else {
				continue;
			};
			if let Some(index) = positions[i] {
				let value = &values[index];
				let side = value.saved(self, &mut body.facts, ty);
				if !literal(value) {
					hidden.push(sides.len());
				}
				sides.push(Side::within(side.interval));
				inputs.push(side);
			} else {
				remaining.push(sides.len());
				let side = signature.facts.new_value(range);
				sides.push(side);
				inputs.push(Side::within(range));
			}
		}
		let mut result = Contract {
			access: Box::new(source.contract.access.bound(positions, values, 0)),
			..Contract::default()
		};
		for field in &source.contract.fields {
			if let Some(index) = positions[field.parameter] {
				let side = field.argument(self, body, &values[index]);
				hidden.push(sides.len());
				sides.push(Side::within(side.interval));
				inputs.push(side);
			} else {
				remaining.push(sides.len());
				sides.push(signature.facts.new_value(field.range()));
				inputs.push(Side::within(field.range()));
				let mut field = field.clone();
				field.parameter = positions[..field.parameter]
					.iter()
					.filter(|p| p.is_none())
					.count();
				result.fields.push(field);
			}
		}
		for clause in &source.contract.preconditions {
			if !remaining.iter().any(|&i| clause.mentions(i)) {
				if let Some(failure) = clause.failure(self.tree, &body.facts, &inputs, |_| None) {
					self.report(
						vec![failure],
						"partial application",
						ConditionOf::Where,
						span,
					);
					return None;
				}
			} else if hidden.iter().any(|&i| clause.mentions(i)) {
				self.error(
					codes::UNPROVED_PRECONDITION,
					"A remaining precondition needs a hidden capture. Write a wrapper that checks it",
					span,
				);
				return None;
			} else {
				result.preconditions.push(clause.substitute(&sides));
			}
		}
		if let Some(range) = Interval::of_type(source.result) {
			sides.push(signature.facts.new_value(range));
		}
		result.guarantees = source
			.contract
			.guarantees
			.iter()
			.filter(|clause| !hidden.iter().any(|&i| clause.mentions(i)))
			.map(|c| c.substitute(&sides))
			.collect();
		Some((result, sides))
	}

	/// A default is a helper taking all previous arguments. Fill any
	/// omitted slots in its signature with the same bound literals.
	fn remaining_defaults(
		&mut self,
		source: &FunctionType,
		positions: &[Option<usize>],
		values: &[Value],
		defaults: &[Option<DefaultArgument>],
		span: SourceSpan,
	) -> Option<Vec<Option<DefaultArgument>>> {
		let mut result = Vec::new();
		let mut arguments = Vec::new();
		let mut body = Body::new(ReturnRule::FieldDefault);
		for (i, default) in defaults.iter().enumerate() {
			let ty = source.parameters[i];
			if let Some(index) = positions[i] {
				let value = &values[index];
				arguments.push(match default {
					Some(DefaultArgument::Entry(default)) => {
						default.supply(value.expression.clone())
					}
					_ => value.expression.clone(),
				});
				continue;
			}
			result.push(match default.clone() {
				Some(
					DefaultArgument::Entry(_)
					| DefaultArgument::Closure(_)
					| DefaultArgument::Constant(_),
				) => default.clone(),
				Some(DefaultArgument::Place(place)) => Some(match place.bound(positions) {
					Ok(place) => DefaultArgument::Place(place),
					Err(literal) => {
						let value = values[literal].clone();
						let side = Interval::of_type(ty)
							.map(|_| Side::within(value.saved(self, &mut body.facts, ty).interval));
						let checked = checked_body(body.clone(), value.into_block().block)?;
						let count = body.locals.len();
						let function =
							self.generated_function("partial_default", span, count, ty, checked);
						DefaultArgument::Helper {
							function,
							result: side,
							summary: Contract::default().into(),
						}
					}
				}),
				Some(DefaultArgument::Helper {
					function,
					result,
					summary,
				}) => {
					let mut original = source.clone();
					original.contract = (*summary).clone();
					original.parameters.truncate(i);
					original.result = Type::Void;
					let (summary, sides) =
						self.partial_contract(&mut body, &original, &positions[..i], values, span)?;
					let helper = self.functions.get(function.0 as usize)?.checked.as_ref()?;
					let (errors, helper_result) = (helper.body.errors, helper.result);
					let inputs = arguments[..helper.parameter_count].to_vec();
					let mut wrapper = body.clone();
					wrapper.errors = errors;
					wrapper.access.interface = (*summary.access).clone();
					self.wrapper_result(&mut wrapper, span)?;
					let kind = ExpressionKind::Call {
						callee: Callee::Function(function),
						arguments: inputs,
					};
					let call = Value::new(kind, helper_result, span);
					let call = self.returned_call(&mut wrapper, &original.contract.access, call)?;
					let checked = checked_body(wrapper, call.into_block().block)?;
					let function = self.generated_function(
						"partial_default",
						span,
						body.locals.len(),
						helper_result,
						checked,
					);
					Some(DefaultArgument::Helper {
						function,
						result: result.map(|s| s.substitute(&sides)),
						summary: summary.into(),
					})
				}
				None => None,
			});
			let ty = match default {
				Some(DefaultArgument::Entry(default)) => default.incoming,
				_ => ty,
			};
			let local = body
				.declare("", span, LocalKind::Parameter, Some(ty))
				.ok()?;
			arguments.push(Value::new(ExpressionKind::Local(local), ty, span).expression);
		}
		// When an argument is omitted after a pattern, the original
		// implementation binds it. Its other inputs include bound literals.
		if let Some(target) = result.iter().find_map(DefaultArgument::implementation) {
			body.errors = source.errors;
			let kind = ExpressionKind::Call {
				callee: Callee::Function(target),
				arguments,
			};
			body.is_async = source.is_async;
			body.access.interface = (*source.contract.access).clone();
			let mut call = self.awaited(Value::new(kind, source.result, span));
			call.effects = Effects::effect(false, source.result != Type::Never);
			let function = self.generated_function(
				"partial_entry",
				span,
				body.locals.len(),
				source.result,
				checked_body(body, call.into_block().block)?,
			);
			DefaultArgument::redirect(&mut result, function);
		}
		Some(result)
	}
}
