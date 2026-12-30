//! A function value carries its visible contract. Conversions are checked
//! as wrappers, including the argument and result conversions they perform.

use fa_parser::{Name, SourceSpan};

use super::{FunctionEntry, ResultState};
use crate::access::Code;
use crate::check::{Checker, checked_body};
use crate::checked::{
	Block, Category, Expression, ExpressionKind, Function, FunctionId, FunctionType,
	FunctionTypeId, Kind, LocalId, Statement, Type,
};
use crate::codes;
use crate::contracts::{Contract, Failure};
use crate::facts::Side;
use crate::intervals::Interval;
use crate::list_items::ListItems;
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
		let mut signature = self.arrow_signature(index)?;
		signature.parameters = signature.parameters.get(skip..)?;
		let variadic = self.check_variadic(signature.parameters)?;
		let is_async = signature.is_async;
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
					self.check_binding(name);
					(self.text(name), name.span(), type_expression)
				}
				_ => (
					"",
					self.span(index),
					syntax::spread(self.tree, index).unwrap_or(index),
				),
			};
			let parameter = self.parameter_type(&mut start, written)?;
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
		// The parser reads the function type of a union member as a lambda.
		let written = signature.result_type.unwrap_or(signature.body);
		start.access.parameters = parameters.len();
		self.dependent_parameters(&mut start, signature.parameters)?;
		self.declare_requirements(&mut start, &signature.requirements)?;
		let result = self.return_type(&mut start, written)?;
		let result = self.success_type(result, self.span(written))?;
		let errors = match signature.errors {
			Some(index) => self.declared_errors(index)?,
			None => Type::Never,
		};
		self.declare_taken(&mut start, signature.parameters, None);
		self.declare_access(
			&mut start,
			parameters.len(),
			&signature.mutations,
			&signature.invalidations,
			false,
		)?;
		let contract = self.signature_contract(
			&mut start,
			ResultState::Known(result),
			signature.preconditions,
			signature.postconditions,
		)?;
		let ty = self.add_signature(FunctionType {
			is_async,
			prints_arguments: false,
			is_lent: false,
			variadic,
			names: FunctionType::parameter_names(&start.locals[..parameters.len()]),
			parameters,
			result,
			errors,
			contract,
		});
		Some(match self.displays() {
			true => self.received_type(ty),
			false => ty,
		})
	}

	/// The value of a function that the source names.
	pub fn function_value(&mut self, function: FunctionId, span: SourceSpan) -> Option<Value> {
		let value = self.value_of_function(function, span)?;
		self.stays_in_renderer(function, span)?;
		Some(value)
	}

	pub(crate) fn value_of_function(
		&mut self,
		function: FunctionId,
		span: SourceSpan,
	) -> Option<Value> {
		let index = function.0 as usize;
		self.read_function(index);
		self.infer_signature(function, span)?;
		let entry = &self.functions[index];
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
		self.check_function_value(index, span)?;
		let signature = self.functions[index].signature.as_ref()?;
		let contract = signature.contract.clone();
		let is_async = signature.start.is_async;
		let prints_arguments = signature.forward.as_ref().is_some_and(
			|forward| matches!(forward.ty, Type::Function(id) if self.types.function(id).prints_arguments),
		);
		let ty = self.add_signature(FunctionType {
			is_async,
			prints_arguments,
			is_lent: false,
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
		let without_text = [
			(
				Kind::Task,
				"A task has no text. Await it and print its result",
			),
			(
				Kind::Function,
				"A function has no text. Call it and print its result",
			),
			(Kind::Subscription, "A subscription has no text"),
			(
				Kind::Cell,
				"A shared value has no text. Print what its methods give",
			),
			(
				Kind::Pointer,
				"A pointer has no text. Read what it designates",
			),
		];
		let ty = value.value_type();
		let is_element = |&member: &Type| self.types.is_element(member);
		let mut without_text = without_text.into_iter();
		let message = if self.types.members(&ty).iter().any(is_element) {
			"An element has no text. Render it, or print one of its properties"
		} else if let Some((_, message)) =
			without_text.find(|&(kind, _)| self.types.alternative(ty, kind).is_some())
		{
			message
		} else {
			return Some(());
		};
		self.error(codes::PRINT_VOID, message, value.span());
		None
	}

	/// Whether the type holds a function, a task, a subscription or a shared value, which are no
	/// data.
	pub fn lacks_equality(&self, ty: Type) -> bool {
		self.types.contains_type([ty], |item| {
			matches!(
				item,
				Type::Function(_) | Type::Task(_) | Type::Subscription | Type::Cell(_)
			) || self.error_types.lacks_equality(item)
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
		// The place of the function is read before the arguments run.
		let (values, effects) = body.selecting(|body, mark| {
			let (values, effects) = self.indirect_arguments(body, &signature, arguments, span)?;
			let last = values.last().map_or(span, Value::span);
			self.check_held(body, &function.expression, mark, last)?;
			Some((values, effects))
		})?;
		let effects = function.effects.then(effects);
		if !effects.completes {
			if signature.prints_arguments {
				// No line will be formatted, but earlier arguments must still be printable.
				for value in &values {
					self.console_item(value)?;
				}
			}
			let prefix = std::iter::once(function.expression)
				.chain(values.into_iter().map(|value| value.expression));
			return Some(Value::stopped_operands(prefix, effects, span));
		}
		self.invoke(
			body,
			&signature,
			(function, Some("function value")),
			values,
			effects,
			span,
		)
	}

	fn indirect_arguments(
		&mut self,
		body: &mut Body<'tree>,
		signature: &FunctionType,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<(Vec<Value>, Effects)> {
		if signature.prints_arguments {
			let (values, effects) = self.console_arguments(body, arguments, None, span);
			return Some((values?, effects));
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
		let (values, mut effects) = self.call_arguments(
			body,
			prefix,
			&parameters[..fixed],
			None,
			Some(&signature.contract),
		);
		self.argument_count(
			"function value",
			span,
			prefix,
			parameters[..fixed].iter().map(|(name, _)| *name),
		)?;
		let mut values = values?;
		if signature.variadic && effects.completes {
			let array = self.after_arguments(
				body,
				values.iter().map(|v| &v.expression),
				|checker, body| {
					let (expected, mutable) = (parameters[fixed].1, signature.mutates(fixed));
					if signature.contract.access.takes(fixed) {
						let items = ListItems::Arguments(tail);
						return checker.array_literal(body, items, span, Wants::Type(expected));
					}
					checker.variadic_value(body, tail, span, expected, mutable, None)
				},
			)?;
			effects = effects.then(array.effects);
			values.push(array);
		}
		Some((values, effects))
	}

	pub(crate) fn invoke(
		&mut self,
		body: &mut Body<'tree>,
		signature: &FunctionType,
		(function, site): (Value, Option<&str>),
		values: Vec<Value>,
		effects: Effects,
		span: SourceSpan,
	) -> Option<Value> {
		let mut values = if signature.prints_arguments {
			vec![self.console_line(values, span)?]
		} else {
			values
		};
		let fact = self.leaves_blocks(body, signature.result, |checker, body| {
			checker.check_arguments(body, &values, |_, _| true)?;
			if site.is_some() {
				checker.capture_effects(body, &function, (&values, true), span)?;
			}
			let called = site.map(|site| (&function.expression, site));
			checker.invocation_fact(body, signature, &mut values, span, called)
		})?;
		if site.is_some() {
			self.exclusive_call(
				body,
				&signature.contract.access,
				&values,
				Code::of(body, &self.types, &function.expression),
				span,
			);
		}
		let mut statements = Vec::new();
		let mut arguments = Vec::new();
		for (position, value) in values.into_iter().enumerate() {
			if signature.contract.access.returns_from(position)
				&& !matches!(value.expression.kind, ExpressionKind::Local(_))
			{
				let local = if crate::iteration::place_root(&value.expression).is_some() {
					self.borrow_argument(body, value, &mut statements)?
				} else {
					self.bind_argument(
						body,
						signature.parameters[position],
						value,
						&mut statements,
					)?
				};
				arguments.push(self.local_value(body, local, span)?.expression);
			} else {
				arguments.push(value.expression);
			}
		}
		let kind = ExpressionKind::IndirectCall {
			callee: Box::new(function.expression),
			arguments,
		};
		let call = Value::new(kind, signature.result, span).called(fact, effects);
		let call = if statements.is_empty() {
			call
		} else {
			let mut block = call.into_block();
			block.block.statements.splice(..0, statements);
			block.into_value(span)
		};
		self.returned_call(body, &signature.contract.access, call)
	}

	pub(super) fn invocation_fact(
		&mut self,
		body: &mut Body<'tree>,
		signature: &FunctionType,
		values: &mut Vec<Value>,
		span: SourceSpan,
		called: Option<(&Expression, &str)>,
	) -> Option<CallFact> {
		self.supply_requirements(body, &signature.contract.access, values, span)?;
		let inputs: Vec<_> = values
			.iter()
			.zip(signature.parameters.iter().copied())
			.filter(|(_, ty)| Interval::tracked(*ty).is_some())
			.collect();
		let mut sides = inputs
			.iter()
			.map(|(value, ty)| value.saved(self, &mut body.facts, *ty))
			.collect();
		signature
			.contract
			.append_fields(self, body, values, &mut sides)?;
		let outcome = signature.contract.require(self, body, &inputs, &sides);
		let site = called.map(|(_, site)| site);
		self.report_call(outcome, site.unwrap_or("function value"), span)?;
		self.apply_access(body, &signature.contract.access, values, span)?;
		if signature.is_async {
			self.wait_for_call(body, called.map(|(function, _)| function), values, span)?;
		}
		if site.is_some() {
			self.forwarded_errors(body, values, &signature.parameters, span)?;
			if signature.errors != Type::Never {
				self.fails(body, signature.errors, site, span)?;
			}
		}
		body.stops_at(signature.result, span);
		if body.starting(span).is_some() {
			return Some(CallFact::Result(None));
		}
		let contract = &signature.contract;
		Some(contract.success(self, body, values, sides, signature.result))
	}

	pub(super) fn report_call(
		&mut self,
		outcome: Result<(), Vec<Failure>>,
		name: &str,
		span: SourceSpan,
	) -> Option<()> {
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
		let compatible = source.prints_arguments
			|| (source.variadic == target.variadic
				&& (!source.variadic || source.parameters.last() == target.parameters.last())
				&& source.parameters.len() == target.parameters.len()
				&& source
					.parameters
					.iter()
					.zip(&target.parameters)
					.all(|(&takes, &offered)| self.types.accepts(takes, offered)));
		if source.is_async && !target.is_async {
			let message = format!(
				"This function can wait, but {} never does: call it in a lambda to keep the thread meanwhile, or write `async` before the type",
				self.describe(Type::Function(expected))
			);
			self.error(codes::ASYNC_FUNCTION, message, value.span());
			return None;
		}
		if !compatible
			|| target.result != Type::Void && !self.types.accepts(target.result, source.result)
			|| !self.types.accepts(target.errors, source.errors)
		{
			return Some(value);
		}
		let span = value.span();
		if target.result != Type::Void
			&& self.types.ownership(source.result) == Category::Unique
			&& self.types.ownership(target.result) != Category::Unique
		{
			self.error(
				codes::UNIQUE_COPY,
				"A function adapter cannot take data from a resource result. Select the data in the function body",
				span,
			);
			return None;
		}
		if source.is_lent && !target.is_lent {
			let message = "A component receives this function, which can use the values of its parent: only another component can keep it. Write a lambda that calls it, or give it to a component";
			self.error(codes::LENT_VALUE_KEPT, message, span);
			return None;
		}
		if target.is_lent
			&& !source.is_lent
			&& target.result.has_values()
			&& let ExpressionKind::Closure(code, _) = value.expression.kind
		{
			self.only_computes(code, span);
		}
		self.compatible_access(&source.contract.access, &target.contract.access, span)?;
		let mut body = Body::new(ReturnRule::Written(target.result));
		body.is_async = target.is_async;
		body.declare("", span, LocalKind::Parameter, Some(value.value_type()))
			.ok()?;
		for (i, &ty) in target.parameters.iter().enumerate() {
			body.declare(
				"",
				span,
				if target.mutates(i) {
					LocalKind::Mutable
				} else {
					LocalKind::Parameter
				},
				Some(ty),
			)
			.ok()?;
		}
		self.wrapper_requirements(&mut body, &target.contract.access, span)?;
		body.access.interface = target.contract.access.bound(&[], &[], 1);
		self.wrapper_result(&mut body, span)?;
		let mut sides = target.inputs(&mut body, 1)?;
		target.contract.assume(&mut body, &sides);
		let mut args = Vec::new();
		for i in 0..target.parameters.len() {
			let local = self.local_value(&mut body, LocalId(i as u32 + 1), span)?;
			args.push(if source.prints_arguments {
				local
			} else {
				self.record_store(&mut body, local, source.parameters[i])?
			});
		}
		if source.prints_arguments && target.variadic {
			let tail = args.len() - 1;
			let parts = args
				.into_iter()
				.enumerate()
				.map(|(i, value)| (i == tail, value));
			args = vec![self.spread_line(&mut body, parts, span)?];
		}
		let function = self.local_value(&mut body, LocalId(0), span)?;
		let result = self.invoke(
			&mut body,
			&source,
			(function, None),
			args,
			Effects::NONE,
			span,
		)?;
		let result = self.awaited(result);
		let offset = sides.len() - target.contract.fields.len();
		for (i, field) in target.contract.fields.iter().enumerate() {
			if field.exit {
				sides[offset + i] = field.input(&mut body, 1)?;
			}
		}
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
			&& source.is_async == target.is_async
			&& source.result == target.result
			&& source.errors == target.errors
			&& source.requirements() == target.requirements()
			&& source.requirements().iter().all(|&ty| {
				source.contract.access.writes_requirement(ty)
					== target.contract.access.writes_requirement(ty)
			})
			&& (0..source.parameters.len()).all(|i| source.mutates(i) == target.mutates(i))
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
			self.record_store(&mut body, result, target.result)?
				.into_block()
				.block
		};
		body.errors = target.errors;
		let mut checked = checked_body(body, block)?;
		for (i, parameter) in checked.locals[1..=target.parameters.len()]
			.iter_mut()
			.enumerate()
		{
			parameter.writes_through = target.mutates(i);
		}
		let adapter = self.generated_function(
			"adapter",
			span,
			target.parameters.len() + 1,
			target.result,
			checked,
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
		// The body of a loop rehearsal is discarded together with its closures.
		// Their captures still need identifiers that no function shares.
		if self.loops.is_rehearsal() {
			self.discarded_closures += 1;
			return FunctionId(u32::MAX - self.discarded_closures);
		}
		let id = FunctionId(self.functions.len() as u32);
		let identity = self.generated_identity();
		let asked_at = (self.holder).and_then(|holder| self.functions[holder].asked_at);
		self.functions.push(FunctionEntry::generated(Function {
			name: format!("%{prefix}"),
			identity,
			is_reused: false,
			span,
			parameter_count,
			result,
			body,
			outside: None,
			asked_at,
		}));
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

	pub(crate) fn inputs(&self, body: &mut Body, start: usize) -> Option<Vec<Side>> {
		let mut inputs: Vec<_> = (start..start + self.parameters.len())
			.filter_map(|i| body.parameter_side(LocalId(i as u32)))
			.collect();
		for field in &self.contract.fields {
			inputs.push(field.input(body, start)?);
		}
		Some(inputs)
	}
}

impl Contract {
	pub(crate) fn assume(&self, body: &mut Body, sides: &[Side]) {
		for clause in &self.preconditions {
			body.facts = clause.learned(&body.facts, sides);
		}
	}

	pub(super) fn require(
		&self,
		checker: &Checker,
		body: &mut Body,
		inputs: &[(&Value, Type)],
		sides: &[Side],
	) -> Result<(), Vec<Failure>> {
		let facts = &body.facts;
		let failures: Vec<_> = self
			.preconditions
			.iter()
			.filter_map(|clause| {
				clause.failure(checker.tree, facts, sides, |i| inputs.get(i).copied())
			})
			.collect();
		if !failures.is_empty() {
			return Err(failures);
		}
		Ok(())
	}

	/// Called only on the success edge, after recording any failure and
	/// forgetting the observations the invocation may have changed.
	pub(super) fn success(
		&self,
		checker: &Checker,
		body: &mut Body,
		values: &[Value],
		mut sides: Vec<Side>,
		result: Type,
	) -> CallFact {
		let offset = sides.len() - self.fields.len();
		for (i, field) in self.fields.iter().enumerate() {
			if field.exit {
				sides[offset + i] = field.argument(checker, body, &values[field.parameter]);
			}
		}
		let facts = &mut body.facts;
		let value = if self.guarantees.is_empty() {
			None
		} else {
			Interval::of_type(result).map(|range| facts.new_value(range))
		};
		sides.extend(value);
		for clause in &self.guarantees {
			*facts = clause.learned(facts, &sides);
		}
		CallFact::Result(value.map(|side| facts.resolve(side)))
	}
}
