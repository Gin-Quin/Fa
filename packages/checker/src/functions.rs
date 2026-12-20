//! Functions: their signatures, collected before any body so that a function can be called
//! above its declaration, their bodies, and the calls.

use fa_parser::{Node, SourceSpan};

use crate::check::{Checker, checked_body};
use crate::checked::{Builtin, Callee, Expression, ExpressionKind, Function, FunctionId, Type};
use crate::codes;
use crate::expressions::{Outcome, Value, Wants, describe};
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::statements;
use crate::syntax::{self, Later, ParameterView, View};

pub struct FunctionEntry<'tree> {
	pub name: &'tree str,
	/// `None` for a declaration of a later level, which is already reported.
	pub shape: Option<Shape<'tree>>,
	pub result: ResultState,
	pub is_checked: bool,
	/// The checked function, when its body has no error.
	pub checked: Option<Function>,
}

pub struct Shape<'tree> {
	pub parameters: Vec<Parameter<'tree>>,
	pub body: usize,
	pub is_result_written: bool,
}

#[derive(Clone, Copy)]
pub struct Parameter<'tree> {
	pub name: &'tree str,
	pub name_span: SourceSpan,
	pub value_type: Option<Type>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultState {
	Known(Type),
	/// An expression body without a written type: its type is the type of the expression.
	ToInfer,
	/// The body is being checked to infer the result: a call now is a recursion.
	Inferring,
	/// The result can't be known: the error is already reported.
	Failed,
}

impl<'tree> Checker<'tree> {
	pub fn collect_signatures(&mut self, statements: &'tree [usize]) {
		for &statement in statements {
			match syntax::view(self.tree, statement) {
				View::Function(function) => {
					let name = self.text(function.name);
					let name_span = function.name.span();
					if self.function_named(name).is_some() {
						self.error(
							codes::DECLARED_TWICE,
							format!(
								"`{name}` is already declared: give this function another name"
							),
							name_span,
						);
					}
					let (shape, result) = match function.signature {
						Ok(signature) => self.shape(signature),
						Err((later, span)) => {
							self.later(later, span);
							(None, ResultState::Failed)
						}
					};
					self.functions.push(FunctionEntry {
						name,
						shape,
						result,
						is_checked: false,
						checked: None,
					});
				}
				View::Declaration { name, .. } => {
					let name = self.text(name);
					self.top_level_values.push(name);
				}
				_ => {}
			}
		}
	}

	fn shape(
		&mut self,
		signature: syntax::SignatureView<'tree>,
	) -> (Option<Shape<'tree>>, ResultState) {
		let mut parameters: Vec<Parameter<'tree>> = Vec::new();
		for &index in signature.parameters {
			let Some(parameter) = self.parameter(index) else {
				continue;
			};
			if parameters.iter().any(|other| other.name == parameter.name) {
				self.error(
					codes::DECLARED_TWICE,
					format!(
						"`{}` is already a parameter: give this one another name",
						parameter.name
					),
					parameter.name_span,
				);
			}
			parameters.push(parameter);
		}
		let is_block = matches!(syntax::view(self.tree, signature.body), View::Block(_));
		let result = match signature.result_type {
			Some(index) => self
				.written_type(index, true)
				.map_or(ResultState::Failed, ResultState::Known),
			None if is_block => ResultState::Known(Type::Void),
			None => ResultState::ToInfer,
		};
		let shape = Shape {
			parameters,
			body: signature.body,
			is_result_written: signature.result_type.is_some(),
		};
		(Some(shape), result)
	}

	fn parameter(&mut self, index: usize) -> Option<Parameter<'tree>> {
		match syntax::parameter(self.tree, index) {
			ParameterView::Typed {
				name,
				type_expression,
			} => Some(Parameter {
				name: self.text(name),
				name_span: name.span(),
				value_type: self.written_type(type_expression, false),
			}),
			ParameterView::Untyped(name) => {
				let text = self.text(name);
				self.error(
					codes::UNTYPED_PARAMETER,
					format!("The parameter `{text}` has no type: write it, like `{text}: Integer`"),
					name.span(),
				);
				Some(Parameter {
					name: text,
					name_span: name.span(),
					value_type: None,
				})
			}
			ParameterView::Later(later, name) => {
				let span = self.span(index);
				self.later(later, span);
				// the name is still declared, so that its uses report nothing more
				name.map(|name| Parameter {
					name: self.text(name),
					name_span: name.span(),
					value_type: None,
				})
			}
			ParameterView::Invalid => None,
		}
	}

	pub fn function_named(&self, name: &str) -> Option<FunctionId> {
		self.functions
			.iter()
			.position(|function| function.name == name)
			.map(|position| FunctionId(position as u32))
	}

	fn function(&self, id: FunctionId) -> Option<&FunctionEntry<'tree>> {
		self.functions.get(id.0 as usize)
	}

	fn function_mut(&mut self, id: FunctionId) -> Option<&mut FunctionEntry<'tree>> {
		self.functions.get_mut(id.0 as usize)
	}

	pub fn check_functions(&mut self) {
		for position in 0..self.functions.len() {
			self.check_function(FunctionId(position as u32));
		}
	}

	/// Checks the body of a function, once: either in the order of the source, or earlier, when
	/// a call needs its inferred result.
	fn check_function(&mut self, id: FunctionId) {
		let Some(entry) = self.function_mut(id) else {
			return;
		};
		if entry.is_checked {
			return;
		}
		entry.is_checked = true;
		let Some(shape) = &entry.shape else {
			return;
		};
		let name = entry.name;
		let (parameters, body_index, is_result_written) = (
			shape.parameters.clone(),
			shape.body,
			shape.is_result_written,
		);
		if entry.result == ResultState::ToInfer {
			entry.result = ResultState::Inferring;
		}
		let result = entry.result;
		let return_rule = match result {
			ResultState::Known(result) if is_result_written => ReturnRule::Written(result),
			_ => ReturnRule::NotWritten,
		};
		let mut body = Body::new(return_rule);
		for parameter in &parameters {
			// a parameter given twice is already reported
			let _ = body.declare(
				parameter.name,
				parameter.name_span,
				LocalKind::Parameter,
				parameter.value_type,
				None,
			);
		}
		let wants = match return_rule {
			ReturnRule::Written(Type::Void) | ReturnRule::TopLevel => None,
			ReturnRule::Written(_) => Some(Wants::Value),
			ReturnRule::NotWritten if result == ResultState::Inferring => Some(Wants::Any),
			ReturnRule::NotWritten => None,
		};
		let ending = statements::function_body(self, &mut body, body_index, wants);
		let outcome = ending.as_ref().map(|(_, outcome)| outcome);
		let result_type = self.function_result(&body, body_index, result, outcome);
		self.report_unused(&body);
		let checked = match (ending, result_type) {
			(Some((block, _)), Some(result)) => checked_body(body, block).map(|body| Function {
				name: name.to_string(),
				parameter_count: parameters.len(),
				result,
				body,
			}),
			_ => None,
		};
		if let Some(entry) = self.function_mut(id) {
			entry.checked = checked;
			if entry.result == ResultState::Inferring {
				entry.result = result_type.map_or(ResultState::Failed, ResultState::Known);
			}
		}
	}

	/// The result type of a checked body, and the errors of its ending.
	fn function_result(
		&mut self,
		body: &Body<'tree>,
		body_index: usize,
		result: ResultState,
		outcome: Option<&Outcome>,
	) -> Option<Type> {
		match (result, outcome?) {
			(ResultState::Known(Type::Void), _) => Some(Type::Void),
			(
				ResultState::Known(expected),
				Outcome::Value {
					value_type, span, ..
				},
			) => self
				.expect_type(*value_type, *span, expected, "The result of this function")
				.then_some(expected),
			(ResultState::Known(expected), Outcome::Void) => {
				let end = self.span(body_index).end;
				self.error(
					codes::MISSING_RESULT,
					format!(
						"This function gives {}, but its end gives none: end it with a value or a `return`",
						describe(expected)
					),
					SourceSpan::new(end.saturating_sub(1), end),
				);
				None
			}
			(ResultState::Known(expected), Outcome::Leaves) => Some(expected),
			(ResultState::Inferring, outcome) => self.inferred(body, outcome),
			(ResultState::ToInfer | ResultState::Failed, _) => None,
		}
	}

	/// The result type of a function whose body is an expression without a written type.
	fn inferred(&mut self, body: &Body<'tree>, outcome: &Outcome) -> Option<Type> {
		let inferred = match outcome {
			Outcome::Value { value_type, .. } => *value_type,
			Outcome::Void | Outcome::Leaves => Type::Void,
		};
		if let (Some(span), false) = (body.bare_return, inferred == Type::Void) {
			self.error(
				codes::MISSING_RESULT,
				format!(
					"This `return` gives no value, but the function gives {}: write the result type and `return` a value",
					describe(inferred)
				),
				span,
			);
			return None;
		}
		Some(inferred)
	}

	/// Checks a call: of a function of the file, or of a built-in.
	pub fn call(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		callee: usize,
		arguments: &'tree [usize],
	) -> Option<Value> {
		let target = self.callee(body, callee);
		let values: Vec<Option<Value>> = arguments
			.iter()
			.map(|&argument| self.argument(body, argument))
			.collect();
		let span = self.span(index);
		let (callee, value_type, values) = match target? {
			Callee::Function(id) => {
				let value_type = self.function_call(id, span, arguments, &values);
				(Callee::Function(id), value_type, values)
			}
			Callee::Builtin(builtin) => {
				self.printed(arguments, &values);
				(Callee::Builtin(builtin), Some(Type::Void), values)
			}
		};
		let arguments: Option<Vec<Expression>> = values
			.into_iter()
			.map(|value| value.map(|value| value.expression))
			.collect();
		Some(Value::new(
			ExpressionKind::Call {
				callee,
				arguments: arguments?,
			},
			value_type?,
			span,
		))
	}

	fn argument(&mut self, body: &mut Body<'tree>, argument: usize) -> Option<Value> {
		if let Node::Assignment { .. } = syntax::node(self.tree, argument) {
			let span = self.span(argument);
			self.later(
				Later {
					construct: "a named argument",
					level: 2,
				},
				span,
			);
			return None;
		}
		self.value(body, argument)
	}

	/// What a call calls, or `None` after an error.
	fn callee(&mut self, body: &Body<'tree>, callee: usize) -> Option<Callee> {
		let span = self.span(callee);
		match syntax::view(self.tree, callee) {
			View::Name(name) => {
				let text = self.text(name);
				if body.lookup(text).is_some() {
					self.error(
						codes::NOT_CALLABLE,
						format!("`{text}` is a value, not a function: it can't be called"),
						span,
					);
					return None;
				}
				if let Some(id) = self.function_named(text) {
					return Some(Callee::Function(id));
				}
				self.unknown_name(body, text, span);
				None
			}
			View::Access(operands) => self.builtin(body, operands, span),
			View::Invalid => None,
			_ => {
				self.later(
					Later {
						construct: "a call of a function value",
						level: 2,
					},
					span,
				);
				None
			}
		}
	}

	/// `console.log` or `console.error`.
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
		match names.as_slice() {
			[Some("console"), Some(member)] if body.lookup("console").is_none() => match *member {
				"log" => Some(Callee::Builtin(Builtin::ConsoleLog)),
				"error" => Some(Callee::Builtin(Builtin::ConsoleError)),
				_ => {
					self.error(
						codes::UNKNOWN_MEMBER,
						format!(
							"`console` has no `{member}`: use `console.log` or `console.error`"
						),
						span,
					);
					None
				}
			},
			_ => {
				self.later(
					Later {
						construct: "a method",
						level: 2,
					},
					span,
				);
				None
			}
		}
	}

	/// Reports a name that is neither a local nor a function.
	pub fn unknown_name(&mut self, body: &Body<'tree>, name: &str, span: SourceSpan) {
		let in_function = body.return_rule != ReturnRule::TopLevel;
		if in_function && self.top_level_values.contains(&name) {
			self.later(
				Later {
					construct: "reading a top-level value in a function",
					level: 2,
				},
				span,
			);
		} else {
			self.undeclared(name, span);
		}
	}

	/// The result type of a call of a function of the file, after checking its arguments.
	fn function_call(
		&mut self,
		id: FunctionId,
		span: SourceSpan,
		arguments: &[usize],
		values: &[Option<Value>],
	) -> Option<Type> {
		let entry = self.function(id)?;
		let name = entry.name;
		let parameters = entry.shape.as_ref()?.parameters.clone();
		if let Some(missing) = parameters.get(arguments.len()) {
			self.error(
				codes::MISSING_ARGUMENT,
				format!(
					"`{name}` needs an argument for `{}`: add it to the call",
					missing.name
				),
				span,
			);
		} else if let Some(&extra) = arguments.get(parameters.len()) {
			let extra_span = self.span(extra);
			self.error(
				codes::TOO_MANY_ARGUMENTS,
				format!(
					"`{name}` takes {} arguments: remove this one",
					parameters.len()
				),
				extra_span,
			);
		}
		let mut accepted = arguments.len() == parameters.len();
		for (parameter, value) in parameters.iter().zip(values) {
			if let (Some(expected), Some(value)) = (parameter.value_type, value) {
				let place = format!("The parameter `{}`", parameter.name);
				let (value_type, span) = (value.expression.value_type, value.expression.span);
				accepted &= self.expect_type(value_type, span, expected, &place);
			}
		}
		let result = self.result_of(id, span)?;
		accepted.then_some(result)
	}

	/// The result type of a function, inferring it now when it is not known yet.
	fn result_of(&mut self, id: FunctionId, span: SourceSpan) -> Option<Type> {
		if self.function(id)?.result == ResultState::ToInfer {
			self.check_function(id);
		}
		let entry = self.function_mut(id)?;
		match entry.result {
			ResultState::Known(result) => Some(result),
			ResultState::Inferring => {
				entry.result = ResultState::Failed;
				let name = entry.name;
				self.error(
					codes::RECURSION_WITHOUT_TYPE,
					format!("`{name}` calls itself, directly or through other functions: write its result type, like `(…): Integer =>`"),
					span,
				);
				None
			}
			ResultState::ToInfer | ResultState::Failed => None,
		}
	}

	/// Reports the arguments of `console.log` that have no value.
	fn printed(&mut self, arguments: &[usize], values: &[Option<Value>]) {
		for (&argument, value) in arguments.iter().zip(values) {
			if value
				.as_ref()
				.is_some_and(|value| value.expression.value_type == Type::Void)
			{
				let span = self.span(argument);
				self.error(
					codes::PRINT_VOID,
					"This expression gives no value: there is nothing to print",
					span,
				);
			}
		}
	}
}
