//! A function value carries its visible contract. Conversions are checked
//! as wrappers, including the argument and result conversions they perform.

use fa_parser::{Name, SourceSpan};

use super::{FunctionEntry, ResultState};
use crate::check::{Checker, checked_body};
use crate::checked::{
	Block, ExpressionKind, Function, FunctionId, FunctionType, FunctionTypeId, Kind, LocalId,
	Statement, Type,
};
use crate::codes;
use crate::contracts::{Contract, Failure};
use crate::facts::Side;
use crate::intervals::Interval;
use crate::scopes::{Body, LocalKind, LocalState, ReturnRule};
use crate::syntax::{self, Parameter};
use crate::values::{CallFact, ConditionOf, Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	pub fn function_type(&mut self, index: usize) -> Option<Type> {
		if !syntax::function_generics(self.tree, index).is_empty() {
			self.generic_storage(index);
			return None;
		}
		self.concrete_function_type(index)
	}

	pub(crate) fn concrete_function_type(&mut self, index: usize) -> Option<Type> {
		self.written_signature(index, 0)
	}

	pub fn required_signature(&mut self, index: usize) -> Option<Type> {
		self.nested(self.span(index), 1, |checker| {
			checker.written_signature(index, 1)
		})
	}

	fn written_signature(&mut self, index: usize, skip: usize) -> Option<Type> {
		let mut signature = syntax::specialized_signature(self.tree, index)
			.map_err(|(later, span)| self.later(later, span))
			.ok()?;
		signature.parameters = signature.parameters.get(skip..)?;
		let variadic = self.check_variadic(signature.parameters)?;
		let mut start = Body::new(ReturnRule::NotWritten);
		let mut parameters = Vec::new();
		for &index in signature.parameters {
			let (name, span, written) = match syntax::parameter(self.tree, index) {
				Parameter::Typed {
					name,
					type_expression,
					default,
				} => {
					if let Some(default) = default {
						self.error(
							codes::FUNCTION_TYPE_DEFAULT,
							"A default belongs on a function declaration. Remove it from this type",
							self.span(default),
						);
						return None;
					}
					(self.text(name), name.span(), type_expression)
				}
				_ => (
					"",
					self.span(index),
					syntax::spread(self.tree, index).unwrap_or(index),
				),
			};
			let parameter = self.written_in(&mut start, written, false)?;
			let parameter = self.formal_type(index, parameter);
			if start
				.declare(name, span, LocalKind::Parameter, Some(parameter))
				.is_err()
			{
				self.error(
					codes::DECLARED_TWICE,
					format!("`{name}` is already a parameter"),
					span,
				);
				return None;
			}
			parameters.push(parameter);
		}
		let written = signature.result_type?;
		let result = self.written_in(&mut start, written, true)?;
		let result = self.success_type(result, self.span(written))?;
		let errors = match signature.errors {
			Some(index) => self.declared_errors(index)?,
			None => Type::Never,
		};
		let contract = self.signature_contract(
			&mut start,
			ResultState::Known(result),
			signature.preconditions,
			signature.postconditions,
		)?;
		Some(self.types.function_type(FunctionType {
			prints_arguments: false,
			variadic,
			names: FunctionType::parameter_names(&start.locals[..parameters.len()]),
			parameters,
			result,
			errors,
			contract,
		}))
	}

	pub fn function_value(&mut self, function: FunctionId, span: SourceSpan) -> Option<Value> {
		let index = function.0 as usize;
		self.read_function(index);
		self.infer_signature(function, span)?;
		let entry = &self.functions[index];
		// A slice of a named composition may select a generated built-in
		// method. Its checked inputs are the full public interface.
		if entry.signature.is_none()
			&& entry.name.is_empty()
			&& let Some(checked) = &entry.checked
		{
			let signature = FunctionType {
				prints_arguments: false,
				names: Vec::new(),
				variadic: false,
				parameters: checked
					.body
					.locals
					.iter()
					.take(checked.parameter_count)
					.map(|local| local.value_type)
					.collect(),
				result: checked.result,
				errors: checked.body.errors,
				contract: Contract::default(),
			};
			let ty = self.types.function_type(signature);
			return Some(Value::new(
				ExpressionKind::Closure(function, Vec::new()),
				ty,
				span,
			));
		}
		if entry.signature.is_none() && entry.result == ResultState::Pending {
			self.error(
				codes::RECURSION_WITHOUT_TYPE,
				"A function alias cannot refer to itself",
				entry.declaration.span(),
			);
			return None;
		}
		let signature = entry.signature.as_ref()?;
		let (ResultState::Known(result), ResultState::Known(errors)) = (entry.result, entry.errors)
		else {
			if entry.result == ResultState::Pending || entry.errors == ResultState::Pending {
				self.error(
					codes::RECURSION_WITHOUT_TYPE,
					"Write the result and effects before using this recursive function as a value",
					span,
				);
			}
			return None;
		};
		let parameters = signature
			.parameters()
			.iter()
			.map(|parameter| parameter.value_type)
			.collect::<Option<_>>()?;
		let contract = signature.contract.clone();
		let prints_arguments = signature.forward.as_ref().is_some_and(
			|forward| matches!(forward.ty, Type::Function(id) if self.types.function(id).prints_arguments),
		);
		let ty = self.types.function_type(FunctionType {
			prints_arguments,
			variadic: signature.variadic,
			names: FunctionType::parameter_names(signature.parameters()),
			parameters,
			result,
			errors,
			contract,
		});
		Some(Value::new(
			ExpressionKind::Closure(function, Vec::new()),
			ty,
			span,
		))
	}

	pub fn printable(&mut self, value: &Value) -> Option<()> {
		if self
			.types
			.alternative(value.value_type(), Kind::Function)
			.is_some()
		{
			self.error(
				codes::PRINT_VOID,
				"A function has no text. Call it and print its result",
				value.span(),
			);
			return None;
		}
		Some(())
	}

	pub fn contains_function(&self, ty: Type) -> bool {
		self.types.members(&ty).iter().any(|&item| match item {
			Type::Function(_) => true,
			Type::Table(id) => self.contains_function(self.types.table_item(id)),
			Type::Array(id) => self.contains_function(self.types.item_type(id)),
			Type::Object(id) => self
				.types
				.fields(id)
				.iter()
				.any(|field| self.contains_function(field.value_type)),
			Type::Tagged(id) => self
				.types
				.tagged(id)
				.data()
				.is_some_and(|ty| self.contains_function(ty)),
			_ => false,
		})
	}

	pub fn indirect_call(
		&mut self,
		body: &mut Body<'tree>,
		function: Value,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		if !function.effects.completes {
			return Some(function.at(span));
		}
		let function = self.present(function, "()")?;
		let Type::Function(id) = function.value_type() else {
			self.error(
				codes::NOT_CALLABLE,
				format!("Cannot call {}", self.describe(function.value_type())),
				function.span(),
			);
			self.arguments(body, arguments, &[], None);
			return None;
		};
		if let Some(&named) = arguments
			.iter()
			.find(|&&i| syntax::supplied_argument(self.tree, i).is_some())
		{
			self.error(
				codes::NAMED_INDIRECT_ARGUMENT,
				"Pass arguments to a function value by position",
				self.span(named),
			);
			return None;
		}
		let signature = self.types.function(id).clone();
		if signature.prints_arguments {
			let (values, effects) = self.arguments(body, arguments, &[], None);
			let effects = function.effects.then(effects);
			if !effects.completes {
				let prefix = std::iter::once(function.expression)
					.chain(values?.into_iter().map(|value| value.expression));
				return Some(Value::stopped_operands(prefix, effects, span));
			}
			return self.invoke(body, &signature, function, values?, effects, span);
		}
		let parameters: Vec<_> = signature
			.parameters
			.iter()
			.map(|&ty| ("argument", ty))
			.collect();
		let fixed = parameters.len() - usize::from(signature.variadic);
		let (prefix, tail) = if signature.variadic {
			self.variadic_arguments(arguments, fixed, "")?
		} else {
			(arguments, &[][..])
		};
		let (values, mut effects) = self.arguments(body, prefix, &parameters[..fixed], None);
		self.argument_count(
			"function value",
			span,
			prefix,
			parameters[..fixed].iter().map(|(name, _)| *name),
		)?;
		let mut values = values?;
		if signature.variadic && effects.completes {
			let array = self.array_literal(body, tail, span, Wants::Type(parameters[fixed].1))?;
			effects = effects.then(array.effects);
			values.push(array);
		}
		let effects = function.effects.then(effects);
		if !effects.completes {
			let prefix = std::iter::once(function.expression)
				.chain(values.into_iter().map(|value| value.expression));
			return Some(Value::stopped_operands(prefix, effects, span));
		}
		if signature.errors != Type::Never {
			self.fails(body, signature.errors, Some("function value"), span)?;
		}
		self.invoke(body, &signature, function, values, effects, span)
	}

	pub(super) fn invoke(
		&mut self,
		body: &mut Body<'tree>,
		signature: &FunctionType,
		function: Value,
		values: Vec<Value>,
		effects: Effects,
		span: SourceSpan,
	) -> Option<Value> {
		let values = if signature.prints_arguments {
			vec![self.console_line(values, span)?]
		} else {
			values
		};
		let fact = self.invocation_fact(body, signature, &values, span)?;
		let kind = ExpressionKind::IndirectCall {
			callee: Box::new(function.expression),
			arguments: values.into_iter().map(|value| value.expression).collect(),
		};
		Some(Value::new(kind, signature.result, span).called(fact, effects))
	}

	pub(super) fn invocation_fact(
		&mut self,
		body: &mut Body<'tree>,
		signature: &FunctionType,
		values: &[Value],
		span: SourceSpan,
	) -> Option<CallFact> {
		let inputs: Vec<_> = values
			.iter()
			.zip(signature.parameters.iter().copied())
			.filter(|(_, ty)| Interval::of_type(*ty).is_some())
			.collect();
		let sides = inputs
			.iter()
			.map(|(value, ty)| value.saved(self, &mut body.facts, *ty))
			.collect();
		let outcome = signature
			.contract
			.apply(self, body, &inputs, sides, signature.result);
		let fact = self.report_call(outcome, "function value", span)?;
		if signature.result == Type::Never {
			body.facts.never_reached();
		}
		Some(fact)
	}

	pub(super) fn report_call(
		&mut self,
		outcome: Result<CallFact, Vec<Failure>>,
		name: &str,
		span: SourceSpan,
	) -> Option<CallFact> {
		outcome
			.map_err(|failures| self.report(failures, name, ConditionOf::Where, span))
			.ok()
	}

	pub fn adapt_function(
		&mut self,
		mut value: Value,
		given: FunctionTypeId,
		expected: FunctionTypeId,
	) -> Option<Value> {
		let source = self.types.function(given).clone();
		let target = self.types.function(expected).clone();
		if source.variadic != target.variadic
			|| source.variadic && source.parameters.last() != target.parameters.last()
			|| !source.prints_arguments
				&& (source.parameters.len() != target.parameters.len()
					|| !source
						.parameters
						.iter()
						.zip(&target.parameters)
						.all(|(&takes, &offered)| self.types.accepts(takes, offered)))
			|| target.result != Type::Void && !self.types.accepts(target.result, source.result)
			|| !self.types.accepts(target.errors, source.errors)
		{
			return Some(value);
		}
		let span = value.span();
		let mut body = Body::new(ReturnRule::Written(target.result));
		body.declare("", span, LocalKind::Parameter, Some(value.value_type()))
			.ok()?;
		for &ty in &target.parameters {
			body.declare("", span, LocalKind::Parameter, Some(ty))
				.ok()?;
		}
		let mut sides = target.inputs(&body, 1);
		target.contract.assume(&mut body, &sides);
		let args = (1..=target.parameters.len())
			.map(|i| self.local_value(&mut body, LocalId(i as u32), span))
			.collect::<Option<_>>()?;
		let function = self.local_value(&mut body, LocalId(0), span)?;
		let result = self.invoke(&mut body, &source, function, args, Effects::NONE, span)?;
		if Interval::of_type(target.result).is_some() && result.effects.completes {
			sides.push(result.saved(self, &mut body.facts, target.result));
		}
		let failures = target
			.contract
			.guarantees
			.iter()
			.filter_map(|clause| clause.failure(self.tree, &body.facts, &sides, |_| None))
			.collect();
		self.report(failures, "function type", ConditionOf::Ensures, span);
		let ty = Type::Function(expected);
		if source.parameters == target.parameters
			&& source.result == target.result
			&& source.errors == target.errors
		{
			value.expression.value_type = ty;
			return Some(value);
		}
		let block = if target.result == Type::Void {
			Block {
				statements: vec![Statement::Expression(result.expression)],
				result: None,
			}
		} else {
			result.into_block().block
		};
		body.errors = target.errors;
		let adapter = self.generated_function(
			"adapter",
			span,
			target.parameters.len() + 1,
			target.result,
			checked_body(body, block)?,
		);
		Some(
			Value::new(
				ExpressionKind::Closure(adapter, vec![value.expression]),
				ty,
				span,
			)
			.with(None, value.effects),
		)
	}

	pub fn generated_function(
		&mut self,
		prefix: &str,
		span: SourceSpan,
		parameter_count: usize,
		result: Type,
		body: crate::checked::Body,
	) -> FunctionId {
		let id = FunctionId(self.functions.len() as u32);
		// The body of a loop rehearsal is discarded together with its closures.
		if self.loops.rehearsing == Some(crate::scopes::Rehearsal::Loop) {
			return id;
		}
		self.functions.push(FunctionEntry::generated(Function {
			name: format!("%{prefix}{}", self.generated_count),
			span,
			parameter_count,
			result,
			body,
		}));
		self.generated_count += 1;
		id
	}
}

impl FunctionType {
	pub(super) fn parameter_names(parameters: &[LocalState]) -> Vec<Name> {
		parameters
			.iter()
			.map(|state| {
				if state.name.is_empty() {
					Name::default()
				} else {
					Name::new(state.name_span.start, state.name_span.end)
				}
			})
			.collect()
	}

	pub(crate) fn inputs(&self, body: &Body, start: usize) -> Vec<Side> {
		(start..start + self.parameters.len())
			.filter_map(|i| body.facts.read(LocalId(i as u32)))
			.collect()
	}
}

impl Contract {
	pub(crate) fn assume(&self, body: &mut Body, sides: &[Side]) {
		for clause in &self.preconditions {
			body.facts = clause.learned(&body.facts, sides);
		}
	}

	pub(super) fn apply(
		&self,
		checker: &Checker,
		body: &mut Body,
		inputs: &[(&Value, Type)],
		mut sides: Vec<Side>,
		result: Type,
	) -> Result<CallFact, Vec<Failure>> {
		let facts = &mut body.facts;
		let failures: Vec<_> = self
			.preconditions
			.iter()
			.filter_map(|clause| {
				clause.failure(checker.tree, facts, &sides, |i| inputs.get(i).copied())
			})
			.collect();
		if !failures.is_empty() {
			return Err(failures);
		}
		let value = if self.guarantees.is_empty() {
			None
		} else {
			Interval::of_type(result).map(|range| facts.new_value(range))
		};
		sides.extend(value);
		for clause in &self.guarantees {
			*facts = clause.learned(facts, &sides);
		}
		Ok(CallFact::Result(value.map(|side| facts.resolve(side))))
	}
}
