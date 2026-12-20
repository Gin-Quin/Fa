//! Functions: their signatures, read before any body so that a function can be called above
//! its declaration; the order of their bodies, callees first, so that an inferred result is
//! known before its first call; and the calls.

use fa_parser::{Name, SourceSpan};

use crate::check::{Checker, checked_body};
use crate::checked::{Builtin, Callee, ExpressionKind, Function, FunctionId, Type};
use crate::codes;
use crate::expressions::{Effects, Value, Wants, describe};
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::statements;
use crate::syntax::{self, Parameter, View, later};

pub struct FunctionEntry<'tree> {
	pub name: &'tree str,
	name_span: SourceSpan,
	/// `None` when a part of it is refused: the error is reported, its body is not checked and
	/// its calls report nothing more.
	signature: Option<Signature<'tree>>,
	result: ResultState,
	/// The checked function, when its body has no error.
	pub checked: Option<Function>,
}

struct Signature<'tree> {
	parameters: Vec<(Name, &'tree str, Type)>,
	body: usize,
	is_result_written: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResultState {
	Known(Type),
	/// Given by the body, which is not checked yet.
	Pending,
	/// The result can't be known: the error is already reported.
	Failed,
}

impl<'tree> Checker<'tree> {
	/// Reads every function of the file, then checks their bodies, each callee before its callers.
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
		let calls: Vec<Vec<usize>> = (0..self.functions.len())
			.map(|function| self.calls(function))
			.collect();
		for function in 0..self.functions.len() {
			self.refuse_unwritten_recursion(function, &calls);
		}
		for function in callees_first(&calls) {
			self.check_function(function);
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
		let mut parameters: Vec<(Name, &'tree str, Type)> = Vec::new();
		let mut is_refused = false;
		for &parameter in signature.parameters {
			match self.parameter(parameter, &parameters) {
				Some(parameter) => parameters.push(parameter),
				None => is_refused = true,
			}
		}
		let is_block = matches!(syntax::view(self.tree, signature.body), View::Block(_));
		let result = match signature.result_type {
			Some(written) => ResultState::Known(self.written_type(written, true)?),
			None if is_block => ResultState::Known(Type::Void),
			None => ResultState::Pending,
		};
		let signature = Signature {
			parameters,
			body: signature.body,
			is_result_written: signature.result_type.is_some(),
		};
		(!is_refused).then_some((signature, result))
	}

	/// A parameter of level 0, or `None` after reporting why it is refused.
	fn parameter(
		&mut self,
		index: usize,
		earlier: &[(Name, &'tree str, Type)],
	) -> Option<(Name, &'tree str, Type)> {
		let (name, type_expression) = match syntax::parameter(self.tree, index) {
			Parameter::Typed {
				name,
				type_expression,
			} => (name, type_expression),
			Parameter::Untyped(name) => {
				let text = self.text(name);
				self.error(
					codes::UNTYPED_PARAMETER,
					format!("The parameter `{text}` has no type: write it, like `{text}: Integer`"),
					name.span(),
				);
				return None;
			}
			Parameter::Later(later) => {
				let span = self.span(index);
				self.later(later, span);
				return None;
			}
			Parameter::Invalid => return None,
		};
		let text = self.text(name);
		let value_type = self.written_type(type_expression, false);
		if let Some(later) = self.refused_name(name, true) {
			self.later(later, name.span());
			return None;
		}
		if earlier.iter().any(|(_, other, _)| *other == text) {
			self.error(
				codes::DECLARED_TWICE,
				format!("`{text}` is already a parameter: give this one another name"),
				name.span(),
			);
			return None;
		}
		Some((name, text, value_type?))
	}

	/// The functions of the file that the body of `function` calls.
	fn calls(&self, function: usize) -> Vec<usize> {
		let Some(signature) = self
			.functions
			.get(function)
			.and_then(|entry| entry.signature.as_ref())
		else {
			return Vec::new();
		};
		syntax::called_names(self.tree, signature.body)
			.into_iter()
			.filter_map(|name| self.function_named(self.text(name)))
			.map(|function| function.0 as usize)
			.collect()
	}

	/// A function on a cycle of calls needs a written result type, even when another function of
	/// the cycle has one: its result would otherwise depend on itself.
	fn refuse_unwritten_recursion(&mut self, function: usize, calls: &[Vec<usize>]) {
		let Some(entry) = self.functions.get(function) else {
			return;
		};
		let is_written = entry
			.signature
			.as_ref()
			.is_none_or(|signature| signature.is_result_written);
		if is_written || !reaches(calls, function, function) {
			return;
		}
		let (name, span) = (entry.name, entry.name_span);
		self.error(
			codes::RECURSION_WITHOUT_TYPE,
			format!(
				"`{name}` calls itself, directly or through other functions: write its result type, like `(…): Integer =>`"
			),
			span,
		);
		if let Some(entry) = self.functions.get_mut(function) {
			entry.result = ResultState::Failed;
		}
	}

	pub fn function_named(&self, name: &str) -> Option<FunctionId> {
		self.functions
			.iter()
			.position(|function| function.name == name)
			.map(|position| FunctionId(position as u32))
	}

	fn check_function(&mut self, function: usize) {
		let Some(entry) = self.functions.get(function) else {
			return;
		};
		let Some(signature) = &entry.signature else {
			return;
		};
		let (name, result, body_index) = (entry.name, entry.result, signature.body);
		let parameters = signature.parameters.clone();
		let is_block = matches!(syntax::view(self.tree, body_index), View::Block(_));
		let (return_rule, wants) = match result {
			ResultState::Known(Type::Void) if signature.is_result_written => {
				(ReturnRule::Written(Type::Void), Wants::Discard)
			}
			ResultState::Known(result) if signature.is_result_written => {
				(ReturnRule::Written(result), Wants::Type(result))
			}
			_ if is_block => (ReturnRule::NotWritten, Wants::Discard),
			_ => (ReturnRule::NotWritten, Wants::Any),
		};
		let errors_before = self.error_count();
		let mut body = Body::new(return_rule);
		for &(name, text, value_type) in &parameters {
			// the names are already checked: refused or repeated ones refuse the function
			let _ = body.declare(
				text,
				name.span(),
				LocalKind::Parameter,
				Some(value_type),
				None,
			);
		}
		let block = statements::function_body(self, &mut body, body_index, wants);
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
		self.report_unused(&body, errors_before);
		let checked = block.zip(result).and_then(|(block, result)| {
			let body = checked_body(body, block.block)?;
			Some(Function {
				name: name.to_string(),
				parameter_count: parameters.len(),
				result,
				body,
			})
		});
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
				describe(expected)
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
						describe(inferred)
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
		let parameters: Vec<Type> = match callee {
			Some(Callee::Function(function)) => self
				.functions
				.get(function.0 as usize)
				.and_then(|entry| entry.signature.as_ref())
				.map(|signature| {
					signature
						.parameters
						.iter()
						.map(|(_, _, value_type)| *value_type)
						.collect()
				})
				.unwrap_or_default(),
			_ => Vec::new(),
		};
		let mut values = Some(Vec::with_capacity(arguments.len()));
		let mut effects = Effects::NONE;
		for (position, &argument) in arguments.iter().enumerate() {
			let wants = parameters
				.get(position)
				.map_or(Wants::Value, |&expected| Wants::Type(expected));
			let value = self.argument(body, argument, wants, callee);
			match (value, &mut values) {
				(Some(value), Some(values)) => {
					effects = effects.then(value.effects);
					values.push(value.expression);
				}
				_ => values = None,
			}
		}
		let value_type = match callee? {
			Callee::Builtin(_) => Some(Type::Void),
			Callee::Function(function) => self.function_call(function, span, arguments),
		};
		let kind = ExpressionKind::Call {
			callee: callee?,
			arguments: values?,
		};
		let mut value = Value::new(kind, value_type?, span);
		value.effects = effects.then(Effects::effect(false, true));
		Some(value)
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

	/// The result type of a call of a function of the file, after checking the number of its
	/// arguments. A refused function reports nothing more.
	fn function_call(
		&mut self,
		function: FunctionId,
		span: SourceSpan,
		arguments: &[usize],
	) -> Option<Type> {
		let entry = self.functions.get(function.0 as usize)?;
		let (name, result) = (entry.name, entry.result);
		let parameters = &entry.signature.as_ref()?.parameters;
		let count = parameters.len();
		if let Some((_, missing, _)) = parameters.get(arguments.len()) {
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
		match result {
			ResultState::Known(result) => Some(result),
			ResultState::Pending | ResultState::Failed => None,
		}
	}
}

/// Whether `target` can be reached from the callees of `start`.
fn reaches(calls: &[Vec<usize>], start: usize, target: usize) -> bool {
	let mut seen = vec![false; calls.len()];
	let mut pending: Vec<usize> = calls.get(start).cloned().unwrap_or_default();
	while let Some(function) = pending.pop() {
		if function == target {
			return true;
		}
		if let Some(seen) = seen.get_mut(function).filter(|seen| !**seen) {
			*seen = true;
			pending.extend(calls.get(function).into_iter().flatten());
		}
	}
	false
}

/// Every function once, each after the functions it calls, except along a cycle.
fn callees_first(calls: &[Vec<usize>]) -> Vec<usize> {
	let mut order = Vec::with_capacity(calls.len());
	let mut seen = vec![false; calls.len()];
	for root in 0..calls.len() {
		// each entry is a function and the position of its next callee to visit
		let mut stack = vec![(root, 0)];
		while let Some((function, next)) = stack.pop() {
			if next == 0 {
				match seen.get_mut(function) {
					Some(seen) if !*seen => *seen = true,
					_ => continue,
				}
			}
			match calls.get(function).and_then(|callees| callees.get(next)) {
				Some(&callee) => {
					stack.push((function, next + 1));
					if seen.get(callee) == Some(&false) {
						stack.push((callee, 0));
					}
				}
				None => order.push(function),
			}
		}
	}
	order
}
