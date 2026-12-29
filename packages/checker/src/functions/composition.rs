//! A composition captures its functions once. Calling it runs a generated
//! body with the ordinary argument conversions and contract checks at each step.

use fa_parser::SourceSpan;

use super::DefaultArgument;
use crate::access::Access;
use crate::check::{Checker, checked_body};
use crate::checked::{
	Body as CheckedBody, Callee, ExpressionKind, FunctionId, FunctionType, IntegerBase, LocalId,
	MAXIMUM_DEPTH, Type,
};
use crate::codes;
use crate::contracts::{Clause, Contract};
use crate::facts::{Origin, Side};
use crate::generics::Usage;
use crate::intervals::Interval;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax;
use crate::values::{Effects, Value, Wants};

/// Keep the public type with its target. A generated implementation can
/// use a narrower representation, such as a single string for console output.
#[derive(Clone, Copy)]
pub(crate) struct KnownStep {
	pub function: FunctionId,
	ty: Type,
}

impl KnownStep {
	fn value(self, span: SourceSpan) -> Value {
		Value::new(
			ExpressionKind::Closure(self.function, Vec::new()),
			self.ty,
			span,
		)
	}
}

impl<'tree> Checker<'tree> {
	pub(super) fn known_steps(&self, value: &Value) -> Vec<KnownStep> {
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
		vec![KnownStep {
			function: *id,
			ty: value.value_type(),
		}]
	}

	pub fn composition_slice(
		&mut self,
		value: Value,
		index: usize,
		span: SourceSpan,
	) -> Option<(Value, Vec<KnownStep>)> {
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
			.map(|step| step.value(span))
			.collect::<Vec<_>>();
		let result = if values.len() == 1 {
			values.pop()?
		} else {
			self.compose_steps(values, Effects::NONE, span)?
		};
		Some((result, selected.to_vec()))
	}

	/// A step is captured in the resulting function, so a local generic
	/// function must take the same snapshots as any escaping reference.
	fn composition_step(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		inputs: Option<&[Type]>,
	) -> Option<Value> {
		if let Some(inputs) = inputs {
			let usage = Usage::Step(inputs);
			if self.callback_at(body, index).is_some() {
				return self.callback_instance(body, index, usage);
			}
			if let Some((template, explicit)) = self.generic_at(Some(body), index)
				&& template.is_function()
			{
				let at = self.span(index);
				let id =
					self.applied_function(template, explicit.unwrap_or_default(), at, usage)?;
				return self.function_value(id, at);
			}
		}
		self.value(body, index, Wants::Value)
	}

	pub fn composition(
		&mut self,
		body: &mut Body<'tree>,
		operands: &[usize],
		span: SourceSpan,
		first: Option<FunctionId>,
		wants: Wants,
	) -> Option<(Value, Vec<KnownStep>)> {
		let mut effects = Effects::NONE;
		let mut values: Vec<Value> = Vec::new();
		let mut chain = Some(Vec::new());
		let expected = match wants.value() {
			Wants::Type(Type::Function(id)) => Some(self.types.function(id).parameters.clone()),
			_ => None,
		};
		for &index in operands {
			let value = if let Some(previous) = values.last()
				&& let Type::Function(previous) = previous.value_type()
			{
				let input = self.types.function(previous).result;
				self.composition_step(body, index, Some(&[input]))?
			} else if let Some(first) = first {
				self.function_value(first, self.span(index))?
			} else {
				self.composition_step(body, index, expected.as_deref())?
			};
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
		let signatures = self.step_signatures(&steps)?;
		let first = signatures.first()?;
		let last = signatures.last()?;
		let result = last.result;
		let errors = self.types.union(signatures.iter().map(|step| step.errors));
		let access = self.chain_access(&signatures);
		let (checked, guarantees) = self.chain_body(&steps, &signatures, errors, span, None)?;
		let id = self.generated_function(
			"compose",
			span,
			steps.len() + first.parameters.len(),
			result,
			checked,
		);
		let is_async = signatures.iter().any(|step| step.is_async);
		let ty = self.add_signature(FunctionType {
			is_async,
			prints_arguments: false,
			is_lent: false,
			variadic: first.variadic,
			names: first.names.clone(),
			parameters: first.parameters.clone(),
			result,
			errors,
			contract: Contract {
				access,
				fields: first.contract.fields.clone(),
				preconditions: first.contract.preconditions.clone(),
				guarantees,
			},
		});
		let captures = steps.into_iter().map(|value| value.expression).collect();
		Some(Value::new(ExpressionKind::Closure(id, captures), ty, span).with(None, effects))
	}

	/// Omitted arguments after a pattern use the first step's entry point.
	/// A named chain knows each step and needs no captured functions here.
	pub(super) fn composition_entry(
		&mut self,
		chain: &[KnownStep],
		defaults: &mut [Option<DefaultArgument>],
		span: SourceSpan,
	) -> Option<()> {
		let Some(target) = defaults.iter().find_map(DefaultArgument::implementation) else {
			return Some(());
		};
		let steps = chain
			.iter()
			.map(|step| step.value(span))
			.collect::<Vec<_>>();
		let signatures = self.step_signatures(&steps)?;
		let errors = self.types.union(signatures.iter().map(|step| step.errors));
		let (checked, _) =
			self.chain_body(&steps, &signatures, errors, span, Some((target, defaults)))?;
		let entry = self.generated_function(
			"compose_entry",
			span,
			defaults.len(),
			signatures.last()?.result,
			checked,
		);
		DefaultArgument::redirect(defaults, entry);
		Some(())
	}

	fn step_signatures(&mut self, steps: &[Value]) -> Option<Vec<FunctionType>> {
		let mut signatures = Vec::new();
		for value in steps {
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
			if !signatures.is_empty() && step.mutates(0) {
				self.error(
					codes::COMPOSITION_CHANGE,
					"This step receives a temporary value and can't change it. Return a new value instead",
					value.span(),
				);
				return None;
			}
			signatures.push(step.clone());
		}
		Some(signatures)
	}

	fn chain_access(&self, signatures: &[FunctionType]) -> Box<Access> {
		let mut access = signatures[0].contract.access.clone();
		for step in &signatures[1..] {
			access.then(&step.contract.access);
			for &ty in step.requirements() {
				if !access
					.requirements
					.iter()
					.any(|&a| self.same_requirement(a, ty))
				{
					access.requirements.push(ty);
				}
			}
		}
		access
			.requirements
			.sort_by_cached_key(|&ty| self.requirement_order(ty));
		access
	}

	fn chain_body(
		&mut self,
		steps: &[Value],
		signatures: &[FunctionType],
		errors: Type,
		span: SourceSpan,
		entry: Option<(FunctionId, &[Option<DefaultArgument>])>,
	) -> Option<(CheckedBody, Vec<Clause>)> {
		let first = signatures.first()?;
		let result = signatures.last()?.result;
		let mut body = Body::new(ReturnRule::NotWritten);
		body.is_async = signatures.iter().any(|step| step.is_async);
		if entry.is_none() {
			for value in steps {
				body.declare("", span, LocalKind::Parameter, Some(value.value_type()))
					.ok()?;
			}
		}
		let offset = body.locals.len();
		let access = self.chain_access(signatures);
		body.access.interface = access.bound(&[], &[], offset);
		body.errors = errors;
		let mut inputs = Vec::new();
		for (i, &ty) in first.parameters.iter().enumerate() {
			let local = body
				.declare(
					"",
					span,
					if first.mutates(i) {
						LocalKind::Mutable
					} else {
						LocalKind::Parameter
					},
					Some(ty),
				)
				.ok()?;
			inputs.push(self.local_value(&mut body, local, span)?);
		}
		self.wrapper_requirements(&mut body, &access, span)?;
		let sides = first.inputs(&mut body, offset)?;
		first.contract.assume(&mut body, &sides);
		let result_side = Interval::of_type(result).map(|interval| Side {
			interval,
			origin: Some(Origin::parameter_at(sides.len())),
		});
		let mut statements = Vec::new();
		let at = steps.first()?.span();
		let mut output = if let Some((target, defaults)) = entry {
			// Prove the public contract against the declared types.
			// The implementation accepts optional slots for omissions.
			let fact = self.invocation_fact(&mut body, first, &mut inputs, at, None)?;
			let mut arguments = Vec::new();
			for (position, mut input) in inputs.into_iter().enumerate() {
				if let Some(Some(DefaultArgument::Entry(default))) = defaults.get(position) {
					body.locals[position].value_type = Some(default.incoming);
					input.expression.value_type = default.incoming;
				}
				arguments.push(input.expression);
			}
			let call = ExpressionKind::Call {
				callee: Callee::Function(target),
				arguments,
			};
			Value::new(call, first.result, at).called(fact, Effects::NONE)
		} else {
			let callee = self.local_value(&mut body, LocalId(0), at)?;
			self.invoke(&mut body, first, (callee, None), inputs, Effects::NONE, at)?
		};
		output = self.awaited(output);
		let mut guarantees = Vec::new();
		for (i, step) in signatures.iter().enumerate().skip(1) {
			let at = steps[i].span();
			let offered = output.value_type();
			let expected = if step.prints_arguments && offered.has_values() {
				offered
			} else {
				step.parameters[0]
			};
			let fits = matches!(
				(expected, offered),
				(Type::Integer(range), Type::Integer(_))
					if Interval::of(range).contains(output.side().interval)
			);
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
			let argument = self.typed(&mut body, output, Wants::Type(expected), false)?;
			if i + 1 == signatures.len() {
				// Export only guarantees independent of the private
				// intermediate value. Rebase the final result as well.
				let mut sides = Vec::new();
				if Interval::tracked(expected).is_some() {
					sides.push(Side::within(argument.side().interval));
				}
				sides.extend(
					step.contract
						.fields
						.iter()
						.map(|field| Side::within(field.range())),
				);
				let hidden = sides.len();
				sides.extend(result_side);
				guarantees = step
					.contract
					.guarantees
					.iter()
					.filter(|clause| !(0..hidden).any(|i| clause.mentions(i)))
					.map(|clause| clause.substitute(&sides))
					.collect();
			}
			let local = self.bind_argument(&mut body, expected, argument, &mut statements)?;
			let input = self.local_value(&mut body, local, at)?;
			let callee = if entry.is_some() {
				steps[i].clone()
			} else {
				self.local_value(&mut body, LocalId(i as u32), at)?
			};
			let next = self.invoke(
				&mut body,
				step,
				(callee, None),
				vec![input],
				Effects::NONE,
				at,
			)?;
			output = self.awaited(next);
		}
		let mut block = output.into_block().block;
		block.statements.splice(..0, statements);
		Some((checked_body(body, block)?, guarantees))
	}
}
