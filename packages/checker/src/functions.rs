//! Functions: their signatures, read before any body so that a function can be called above
//! its declaration; their bodies, checked in order or earlier, when a call needs an inferred
//! result; the calls; and the cycles of calls.

use fa_parser::{Name, SourceSpan};

use crate::check::{Checker, checked_body};
use crate::checked::{Builtin, Callee, ExpressionKind, Function, FunctionId, Type};
use crate::codes;
use crate::contracts::Clause;
use crate::expressions::{ConditionOf, Effects, Value, Wants};
use crate::facts::{Facts, Side};
use crate::intervals::Interval;
use crate::scopes::{Body, LocalKind, LoopPass, ReturnRule};
use crate::statements;
use crate::syntax::{self, Parameter, View, later};

pub struct FunctionEntry<'tree> {
	pub name: &'tree str,
	name_span: SourceSpan,
	/// `None` when a part of it is refused: the error is reported, its body is not checked and
	/// its calls report nothing more.
	signature: Option<Signature<'tree>>,
	result: ResultState,
	/// Whether the result is given by the body: neither written nor `Void` for a block.
	is_inferred: bool,
	is_checked: bool,
	/// The functions that the body calls, dead code included.
	callees: Vec<usize>,
	/// The checked function, when its body has no error.
	pub checked: Option<Function>,
}

struct Signature<'tree> {
	start: Body<'tree>,
	preconditions: Vec<Clause>,
	guarantees: Vec<Clause>,
	body: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResultState {
	Known(Type),
	/// Given by the body, which is not checked yet, or is being checked.
	Pending,
	/// The result can't be known: the error is already reported.
	Failed,
}

impl<'tree> Checker<'tree> {
	/// Reads every function of the file, then checks their bodies, then refuses the functions
	/// with an inferred result that call themselves, directly or through other functions: the
	/// documentation asks them a written result type.
	pub fn check_functions(&mut self, statements: &'tree [usize]) {
		let mut declarations = Vec::new();
		for &statement in statements {
			match syntax::view(self.tree, statement) {
				View::Function(name) => declarations.push((statement, name)),
				View::Declaration { name, .. } | View::Later(_, Some(name)) => {
					self.top_level_values.push(name);
				}
				_ => {}
			}
		}
		for (statement, name) in declarations {
			self.read_function(statement, name);
		}
		for function in 0..self.functions.len() {
			self.check_function(function);
		}
		for function in 0..self.functions.len() {
			let entry = &self.functions[function];
			if entry.is_inferred && calls_itself(&self.functions, function) {
				let message = format!(
					"`{}` calls itself, directly or through other functions: write its result type, like `(…): Integer =>`",
					entry.name
				);
				self.error(codes::RECURSION_WITHOUT_TYPE, message, entry.name_span);
			}
		}
	}

	fn read_function(&mut self, statement: usize, name: Name) {
		let text = self.text(name);
		if self.function_named(text).is_some() {
			self.error(
				codes::DECLARED_TWICE,
				format!("`{text}` is already declared: give this function another name"),
				name.span(),
			);
		}
		let refused = self.refused_name(name, false);
		if let Some(later) = refused {
			self.later(later, name.span());
		}
		let signature = self.signature(statement).filter(|_| refused.is_none());
		let result = match &signature {
			None => ResultState::Failed,
			Some((_, result)) => *result,
		};
		self.functions.push(FunctionEntry {
			name: text,
			name_span: name.span(),
			signature: signature.map(|(signature, _)| signature),
			result,
			is_inferred: result == ResultState::Pending,
			is_checked: false,
			callees: Vec::new(),
			checked: None,
		});
	}

	/// The signature of the function declared at `index` and its result, or `None` after
	/// reporting what it refuses.
	fn signature(&mut self, index: usize) -> Option<(Signature<'tree>, ResultState)> {
		let signature = match syntax::signature(self.tree, index) {
			Ok(signature) => signature,
			Err((later, span)) => {
				self.later(later, span);
				return None;
			}
		};
		let mut start = Body::new(ReturnRule::NotWritten);
		let mut is_refused = false;
		for &parameter in signature.parameters {
			if self.parameter(parameter, &mut start).is_none() {
				is_refused = true;
			}
		}
		let is_block = matches!(syntax::view(self.tree, signature.body), View::Block(_));
		let result = match signature.result_type {
			Some(written) => {
				let result = self.written_type(written, true)?;
				start.return_rule = ReturnRule::Written(result);
				ResultState::Known(result)
			}
			None if is_block => ResultState::Known(Type::Void),
			None => ResultState::Pending,
		};
		if is_refused {
			return None;
		}
		let preconditions =
			self.clauses(&mut start, signature.preconditions, ConditionOf::Where)?;
		let guarantees = match signature.postconditions.first() {
			Some(&(span, _)) => {
				let mut reading = start.clone();
				self.declare_result(&mut reading, result, span)?;
				let guarantees =
					self.clauses(&mut reading, signature.postconditions, ConditionOf::Ensures)?;
				// a parameter read only by a guarantee is used
				for (parameter, read) in start.locals.iter_mut().zip(&reading.locals) {
					parameter.is_read |= read.is_read;
				}
				guarantees
			}
			None => Vec::new(),
		};
		Some((
			Signature {
				start,
				preconditions,
				guarantees,
				body: signature.body,
			},
			result,
		))
	}

	/// Declares `result` after the parameters, for the guarantees of a function that returns a
	/// value of a written type: its value is the next one, the one a call gives after its
	/// arguments. A parameter can't take its name.
	fn declare_result(
		&mut self,
		body: &mut Body<'tree>,
		result: ResultState,
		span: SourceSpan,
	) -> Option<()> {
		let clash = match result {
			ResultState::Known(result) if result != Type::Void => body
				.declare("result", span, LocalKind::Parameter, Some(result))
				.err(),
			_ => body.lookup("result"),
		};
		let Some(parameter) = clash else {
			return Some(());
		};
		let span = body.local(parameter)?.name_span;
		self.error(
			codes::DECLARED_TWICE,
			"`result` is the value that the function returns in an `ensures`: give this parameter another name",
			span,
		);
		None
	}

	/// The name, the number of parameters and the guarantees of the function being checked.
	pub fn guarantees(&self) -> Option<(&'tree str, usize, &[Clause])> {
		let entry = self.functions.get(self.caller?)?;
		let signature = entry.signature.as_ref()?;
		Some((
			entry.name,
			signature.start.locals.len(),
			&signature.guarantees,
		))
	}

	/// A parameter of level 0, or `None` after reporting why it is refused.
	fn parameter(&mut self, index: usize, body: &mut Body<'tree>) -> Option<()> {
		let (name, type_expression) = match syntax::parameter(self.tree, index) {
			Parameter::Typed {
				name,
				type_expression,
			} => (name, Some(type_expression)),
			Parameter::Untyped(name) if self.refused_name(name, true).is_none() => {
				let text = self.text(name);
				self.error(
					codes::UNTYPED_PARAMETER,
					format!("The parameter `{text}` has no type: write it, like `{text}: Integer`"),
					name.span(),
				);
				return None;
			}
			Parameter::Untyped(name) => (name, None),
			Parameter::Later(later) => {
				let span = self.span(index);
				self.later(later, span);
				return None;
			}
			Parameter::Invalid => return None,
		};
		let text = self.text(name);
		let value_type = type_expression.and_then(|written| self.written_type(written, false));
		if let Some(later) = self.refused_name(name, true) {
			self.later(later, name.span());
			return None;
		}
		if body
			.declare(text, name.span(), LocalKind::Parameter, Some(value_type?))
			.is_err()
		{
			self.error(
				codes::DECLARED_TWICE,
				format!("`{text}` is already a parameter: give this one another name"),
				name.span(),
			);
			return None;
		}
		Some(())
	}

	pub fn function_named(&self, name: &str) -> Option<FunctionId> {
		self.functions
			.iter()
			.position(|function| function.name == name)
			.map(|position| FunctionId(position as u32))
	}

	/// Checks the body of a function once: in the order of the file, or earlier, when a call
	/// needs its inferred result.
	fn check_function(&mut self, function: usize) {
		let Some(entry) = self.functions.get_mut(function) else {
			return;
		};
		if std::mem::replace(&mut entry.is_checked, true) {
			return;
		}
		let Some(signature) = &entry.signature else {
			return;
		};
		let (name, result, body_index) = (entry.name, entry.result, signature.body);
		let mut body = signature.start.clone();
		let parameter_count = body.locals.len();
		let wants = match body.return_rule {
			ReturnRule::Written(Type::Void) => Wants::Discard,
			ReturnRule::Written(result) => Wants::Result(result),
			_ if matches!(syntax::view(self.tree, body_index), View::Block(_)) => Wants::Discard,
			_ => Wants::Any,
		};
		let caller = self.caller.replace(function);
		// Inference checks a body once, even when its caller is rehearsing a loop.
		let loops = std::mem::take(&mut self.loops);
		let block = statements::function_body(self, &mut body, body_index, wants);
		// an end without a value returns too, when it is reached
		if !matches!(wants, Wants::Result(_)) && body.facts.is_reached() {
			let end = self.span(body_index).end;
			self.prove_guarantees(&body, None, SourceSpan::new(end.saturating_sub(1), end));
		}
		let result = match (&block, result) {
			(_, ResultState::Failed) | (None, _) => None,
			(Some(block), ResultState::Known(expected)) => {
				let is_missing = expected != Type::Void
					&& block.effects.completes
					&& block.value_type == Type::Void;
				if is_missing {
					self.missing_result(expected, body_index);
				}
				(!is_missing).then_some(expected)
			}
			(Some(block), ResultState::Pending) => self.inferred(&body, block.value_type),
		};
		if result.is_some() {
			self.report_unused(&body);
		}
		let checked = block.zip(result).and_then(|(block, result)| {
			let body = checked_body(body, block.block)?;
			Some(Function {
				name: name.to_string(),
				parameter_count,
				result,
				body,
			})
		});
		self.caller = caller;
		// A rehearsal that infers a result is not the last one: the next pass reads that result.
		self.loops = LoopPass {
			changed: true,
			..loops
		};
		if let Some(entry) = self.functions.get_mut(function) {
			entry.checked = checked;
			if entry.result == ResultState::Pending {
				entry.result = result.map_or(ResultState::Failed, ResultState::Known);
			}
		}
	}

	fn missing_result(&mut self, expected: Type, body_index: usize) {
		let end = self.span(body_index).end;
		self.error(
			codes::MISSING_RESULT,
			format!(
				"This function gives {}, but its end gives none: end it with a value or a `return`",
				self.describe(expected)
			),
			SourceSpan::new(end.saturating_sub(1), end),
		);
	}

	/// The result type of a function whose body is an expression without a written type.
	fn inferred(&mut self, body: &Body<'tree>, inferred: Type) -> Option<Type> {
		match body.bare_return {
			Some(span) if inferred != Type::Void => {
				self.error(
					codes::MISSING_RESULT,
					format!(
						"This `return` gives no value, but the function gives {}: write the result type and `return` a value",
						self.describe(inferred)
					),
					span,
				);
				None
			}
			_ => Some(inferred),
		}
	}

	/// A call: of a function of the file, or of a built-in.
	pub fn call(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		callee: usize,
		arguments: &'tree [usize],
	) -> Option<Value> {
		let span = self.span(index);
		let callee = self.callee(body, callee);
		let entry = match callee {
			Some(Callee::Function(function)) => self.functions.get(function.0 as usize),
			_ => None,
		};
		let signature = entry.and_then(|entry| entry.signature.as_ref());
		let parameters: Vec<Type> = signature
			.into_iter()
			.flat_map(|signature| &signature.start.locals)
			.filter_map(|parameter| parameter.value_type)
			.collect();
		let mut values = Some(Vec::with_capacity(arguments.len()));
		let mut effects = Effects::NONE;
		for (position, &argument) in arguments.iter().enumerate() {
			let wants = parameters
				.get(position)
				.map_or(Wants::Operand, |&expected| Wants::Type(expected));
			let value = self.argument(body, argument, wants, callee);
			match (value, &mut values) {
				(Some(value), Some(values)) => {
					effects = effects.then(value.effects);
					values.push(value);
				}
				_ => values = None,
			}
		}
		let called = match callee? {
			Callee::Builtin(_) => Some((Type::Void, None)),
			Callee::Function(function) => self.function_call(
				function,
				span,
				arguments,
				&mut body.facts,
				values.as_deref(),
			),
		};
		let kind = ExpressionKind::Call {
			callee: callee?,
			arguments: values?.into_iter().map(|value| value.expression).collect(),
		};
		let (value_type, result) = called?;
		let mut value = Value::new(kind, value_type, span);
		value.effects = effects.then(Effects::effect(false, true));
		Some(value.named(result))
	}

	fn argument(
		&mut self,
		body: &mut Body<'tree>,
		argument: usize,
		wants: Wants,
		callee: Option<Callee>,
	) -> Option<Value> {
		if let View::Assignment { operator: None, .. } = syntax::view(self.tree, argument) {
			let span = self.span(argument);
			self.later(later("a named argument", 2), span);
			return None;
		}
		let value = self.operand(body, argument, wants)?;
		if matches!(callee, Some(Callee::Builtin(_))) && value.value_type() == Type::Void {
			self.error(
				codes::PRINT_VOID,
				"This expression gives no value: there is nothing to print",
				value.span(),
			);
			return None;
		}
		Some(value)
	}

	/// What a call calls, or `None` after an error.
	fn callee(&mut self, body: &mut Body<'tree>, callee: usize) -> Option<Callee> {
		let span = self.span(callee);
		match syntax::view(self.tree, callee) {
			View::Name(name) => {
				let text = self.text(name);
				if let Some(local) = body.lookup(text) {
					body.mark_read(local);
					if body.local(local)?.value_type.is_some() {
						self.error(
							codes::NOT_CALLABLE,
							format!("`{text}` is a value, not a function: it can't be called"),
							span,
						);
					}
					return None;
				}
				if let Some(function) = self.function_named(text) {
					if !self.loops.rehearsing
						&& let Some(caller) = self
							.caller
							.and_then(|caller| self.functions.get_mut(caller))
					{
						caller.callees.push(function.0 as usize);
					}
					return Some(Callee::Function(function));
				}
				self.unknown_name(body, text, span);
				None
			}
			View::Access(operands) => self.builtin(body, operands, span),
			View::Invalid => None,
			View::Later(later, _) => {
				self.later(later, span);
				None
			}
			_ => {
				self.later(later("a call of a function value", 2), span);
				None
			}
		}
	}

	/// `console.log` or `console.error`. A local or a function named `console` is already
	/// refused.
	fn builtin(
		&mut self,
		body: &Body<'tree>,
		operands: &[usize],
		span: SourceSpan,
	) -> Option<Callee> {
		let names: Vec<Option<&str>> = operands
			.iter()
			.map(|&operand| match syntax::view(self.tree, operand) {
				View::Name(name) => Some(self.text(name)),
				_ => None,
			})
			.collect();
		let [Some("console"), Some(member)] = names.as_slice() else {
			self.later(later("a method", 2), span);
			return None;
		};
		if body.lookup("console").is_some() || self.function_named("console").is_some() {
			return None;
		}
		match *member {
			"log" => Some(Callee::Builtin(Builtin::ConsoleLog)),
			"error" => Some(Callee::Builtin(Builtin::ConsoleError)),
			_ => {
				self.error(
					codes::UNKNOWN_MEMBER,
					format!("`console` has no `{member}`: use `console.log` or `console.error`"),
					span,
				);
				None
			}
		}
	}

	/// Check the argument count and preconditions, learn the guarantees, then infer the result
	/// if needed. The result type comes with the value of the call when the guarantees make
	/// one. A refused function reports nothing more.
	fn function_call(
		&mut self,
		function: FunctionId,
		span: SourceSpan,
		arguments: &[usize],
		facts: &mut Facts,
		values: Option<&[Value]>,
	) -> Option<(Type, Option<Side>)> {
		let entry = self.functions.get(function.0 as usize)?;
		let (name, result, is_checked) = (entry.name, entry.result, entry.is_checked);
		let signature = entry.signature.as_ref()?;
		let parameters = &signature.start.locals;
		let count = parameters.len();
		if let Some(parameter) = parameters.get(arguments.len()) {
			let missing = parameter.name;
			let message = format!("`{name}` needs an argument for `{missing}`: add it to the call");
			self.error(codes::MISSING_ARGUMENT, message, span);
			return None;
		}
		if let Some(&extra) = arguments.get(count) {
			let extra_span = self.span(extra);
			self.error(
				codes::TOO_MANY_ARGUMENTS,
				format!("`{name}` takes {count} arguments: remove this one"),
				extra_span,
			);
			return None;
		}
		let value = match values {
			Some(values) => self.call_clauses(function, facts, values, span)?,
			None => None,
		};
		if result == ResultState::Pending && !is_checked {
			// one level deeper: a chain of inferred functions nests like code
			let inferring = self.inferring.replace(name);
			if self.enter(1, span) {
				self.check_function(function.0 as usize);
				self.depth -= 1;
			}
			self.inferring = inferring;
		}
		// an inferred result still pending is on a cycle of calls: its call stays silent, and
		// the function gets `EFF020` at the end
		match self.functions.get(function.0 as usize)?.result {
			ResultState::Known(result) => Some((result, value)),
			ResultState::Pending | ResultState::Failed => None,
		}
	}

	/// Proves the preconditions with the values of the arguments, then learns the guarantees.
	/// The value of the call is `result`, the value after those of the parameters: a new value
	/// of the caller, when the function guarantees something and returns an integer or a
	/// `Boolean`. `None` after reporting a precondition that the call does not prove.
	fn call_clauses(
		&mut self,
		function: FunctionId,
		facts: &mut Facts,
		values: &[Value],
		span: SourceSpan,
	) -> Option<Option<Side>> {
		let entry = self.functions.get(function.0 as usize)?;
		let (name, signature) = (entry.name, entry.signature.as_ref()?);
		// Only integer and Boolean parameters receive values in the signature's facts.
		let mut sides: Vec<_> = values
			.iter()
			.filter(|value| Interval::of_type(value.value_type()).is_some())
			.map(Value::side)
			.collect();
		let failures: Vec<_> = signature
			.preconditions
			.iter()
			.filter_map(|clause| clause.failure(self.tree, facts, &sides))
			.collect();
		if !failures.is_empty() {
			self.report(failures, name, ConditionOf::Where, span);
			return None;
		}
		let mut value = None;
		if let ReturnRule::Written(result) = signature.start.return_rule
			&& let Some(range) = Interval::of_type(result)
			&& !signature.guarantees.is_empty()
		{
			value = Some(facts.new_value(range));
			sides.extend(value);
		}
		for clause in &signature.guarantees {
			*facts = clause.learned(facts, &sides);
		}
		Some(value.map(|side| facts.resolve(side)))
	}
}

/// Whether `start` reaches itself through its calls.
fn calls_itself(functions: &[FunctionEntry], start: usize) -> bool {
	let callees = |function: usize| {
		functions
			.get(function)
			.map(|entry| entry.callees.as_slice())
	};
	let mut seen = vec![false; functions.len()];
	let mut pending: Vec<usize> = callees(start).unwrap_or_default().to_vec();
	while let Some(function) = pending.pop() {
		if function == start {
			return true;
		}
		if let Some(seen) = seen.get_mut(function).filter(|seen| !**seen) {
			*seen = true;
			pending.extend(callees(function).into_iter().flatten());
		}
	}
	false
}
