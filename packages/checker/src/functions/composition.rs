//! A composition captures its functions once. Calling it runs a generated
//! body with the ordinary argument conversions and contract checks at each step.

use fa_parser::SourceSpan;

use crate::check::{Checker, checked_body};
use crate::checked::{
	ExpressionKind, FunctionId, FunctionType, IntegerBase, LocalId, MAXIMUM_DEPTH, Type,
};
use crate::codes;
use crate::contracts::Contract;
use crate::facts::Side;
use crate::intervals::Interval;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax;
use crate::values::{Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	pub(super) fn known_steps(&self, value: &Value) -> Vec<FunctionId> {
		let ExpressionKind::Closure(id, captures) = &value.expression.kind else {
			return Vec::new();
		};
		if !captures.is_empty() {
			return Vec::new();
		}
		let Some(entry) = self.functions.get(id.0 as usize) else {
			return Vec::new();
		};
		if let Some(forward) = entry.signature.as_ref().and_then(|s| s.forward.as_ref())
			&& !forward.steps.is_empty()
		{
			return forward.steps.clone();
		}
		vec![*id]
	}

	pub fn composition_slice(
		&mut self,
		value: Value,
		index: usize,
		span: SourceSpan,
	) -> Option<(Value, Vec<FunctionId>)> {
		let steps = self.known_steps(&value);
		if steps.len() < 2 {
			self.error(
				codes::UNKNOWN_CHAIN,
				"Only a named composition has a known chain of steps",
				span,
			);
			return None;
		}
		let bounds = syntax::range(self.tree, index);
		let mut position = |index| {
			self.constant_integer(index, IntegerBase::Integer)
				.ok()
				.and_then(|number| usize::try_from(number).ok())
				.unwrap_or(usize::MAX)
		};
		let range = if let Some(range) = bounds {
			let start = range.start.map_or(0, &mut position);
			let end = range.end.map_or(steps.len(), |index| {
				position(index).saturating_add(range.inclusive as usize)
			});
			start..end
		} else {
			let start = position(index);
			start..start.saturating_add(1)
		};
		let Some(selected) = steps.get(range).filter(|slice| !slice.is_empty()) else {
			self.error(
				codes::COMPOSITION_INDEX,
				format!("Choose a nonempty range within these {} steps", steps.len()),
				self.span(index),
			);
			return None;
		};
		let mut values = selected
			.iter()
			.map(|&id| self.function_value(id, span))
			.collect::<Option<Vec<_>>>()?;
		let result = if values.len() == 1 {
			values.pop()?
		} else {
			self.compose_steps(values, Effects::NONE, span)?
		};
		Some((result, selected.to_vec()))
	}

	pub fn composition(
		&mut self,
		body: &mut Body<'tree>,
		operands: &[usize],
		span: SourceSpan,
	) -> Option<(Value, Vec<FunctionId>)> {
		let mut effects = Effects::NONE;
		let mut values: Vec<Value> = Vec::new();
		let mut chain = Some(Vec::new());
		for &index in operands {
			let value = self.value(body, index, Wants::Value)?;
			effects = effects.then(value.effects);
			if !effects.completes {
				values.push(value);
				return Some((
					Value::stopped_operands(
						values.into_iter().map(|v| v.expression),
						effects,
						span,
					),
					Vec::new(),
				));
			}
			if !matches!(value.value_type(), Type::Function(_)) {
				self.error(
					codes::COMPOSITION_TYPE,
					"Each step of a composition must be a function",
					value.span(),
				);
				return None;
			}
			if let Some(steps) = &mut chain {
				let known = self.known_steps(&value);
				if known.is_empty() {
					chain = None;
				} else if steps.len() + known.len() > MAXIMUM_DEPTH {
					self.error(
						codes::DEPTH_LIMIT,
						"This composition expands to too many steps",
						span,
					);
					return None;
				} else {
					steps.extend(known);
				}
			}
			values.push(value);
		}
		Some((
			self.compose_steps(values, effects, span)?,
			chain.unwrap_or_default(),
		))
	}

	fn compose_steps(
		&mut self,
		steps: Vec<Value>,
		effects: Effects,
		span: SourceSpan,
	) -> Option<Value> {
		let mut body = Body::new(ReturnRule::NotWritten);
		let mut signatures = Vec::new();
		for value in &steps {
			let Type::Function(id) = value.value_type() else {
				return None;
			};
			let step = self.types.function(id);
			if !signatures.is_empty() && (step.parameters.len() != 1 || step.variadic) {
				self.error(
					codes::COMPOSITION_ARITY,
					"Each following step must take one argument",
					value.span(),
				);
				return None;
			}
			body.declare("", span, LocalKind::Parameter, Some(value.value_type()))
				.ok()?;
			signatures.push(step.clone());
		}
		let first = signatures.first()?;
		let last = signatures.last()?;
		let result = last.result;
		let errors = self.types.union(signatures.iter().map(|step| step.errors));
		body.errors = errors;
		let mut inputs = Vec::new();
		for &ty in &first.parameters {
			let local = body
				.declare("", span, LocalKind::Parameter, Some(ty))
				.ok()?;
			inputs.push(self.local_value(&mut body, local, span)?);
		}
		let sides = first.inputs(&body, steps.len());
		first.contract.assume(&mut body, &sides);
		let result_side =
			Interval::of_type(result).map(|range| body.facts.clone().new_value(range));
		let mut statements = Vec::new();
		let mut output: Option<Value> = None;
		let mut guarantees = Vec::new();
		for (i, step) in signatures.iter().enumerate() {
			let at = steps[i].span();
			if let Some(previous) = output.take() {
				let offered = previous.value_type();
				let expected = step.parameters[0];
				let fits = matches!((expected,offered),(Type::Integer(range),Type::Integer(_)) if Interval::of(range).contains(previous.side().interval));
				if !fits && !self.types.accepts(expected, offered) {
					self.error(
						codes::COMPOSITION_TYPE,
						format!(
							"This step takes {}, but the previous step returns {}",
							self.type_name(expected),
							self.type_name(offered)
						),
						at,
					);
					return None;
				}
				let argument = self.typed(&mut body, previous, Wants::Type(expected), false)?;
				if i + 1 == signatures.len() {
					// Export only guarantees independent of the private
					// intermediate value. Rebase the final result as well.
					let mut sides = Vec::new();
					if Interval::of_type(expected).is_some() {
						sides.push(Side::within(argument.side().interval));
					}
					sides.extend(result_side);
					guarantees = step
						.contract
						.guarantees
						.iter()
						.filter(|clause| {
							Interval::of_type(expected).is_none() || !clause.mentions(0)
						})
						.map(|clause| clause.substitute(&sides))
						.collect();
				}
				let local = self.bind_argument(&mut body, expected, argument, &mut statements)?;
				inputs.push(self.local_value(&mut body, local, at)?);
			}
			let callee = self.local_value(&mut body, LocalId(i as u32), at)?;
			output = Some(self.invoke(
				&mut body,
				step,
				callee,
				std::mem::take(&mut inputs),
				Effects::NONE,
				at,
			)?);
		}
		let mut block = output?.into_block().block;
		block.statements.splice(..0, statements);
		let id = self.generated_function(
			"compose",
			span,
			steps.len() + first.parameters.len(),
			result,
			checked_body(body, block)?,
		);
		let ty = self.types.function_type(FunctionType {
			variadic: first.variadic,
			names: first.names.clone(),
			parameters: first.parameters.clone(),
			result,
			errors,
			contract: Contract {
				preconditions: first.contract.preconditions.clone(),
				guarantees,
			},
		});
		let captures = steps.into_iter().map(|value| value.expression).collect();
		Some(Value::new(ExpressionKind::Closure(id, captures), ty, span).with(None, effects))
	}
}
