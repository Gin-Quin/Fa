//! Anonymous functions use the expected parameters and contract. Each nested
//! body has independent flow facts, errors and loop exits.

use fa_parser::{Node, SourceSpan};

use super::ResultState;
use crate::check::{Checker, checked_body};
use crate::checked::{Expression, ExpressionKind, FunctionType, Type};
use crate::codes;
use crate::scopes::{Body, LocalKind, LoopPass, ReturnRule};
use crate::statements;
use crate::syntax::{self, Parameter, later};
use crate::values::{Value, Wants};

impl<'tree> Checker<'tree> {
	pub fn lambda(
		&mut self,
		outer: &mut Body<'tree>,
		index: usize,
		expected: Option<&FunctionType>,
		infer_result: bool,
	) -> Option<Value> {
		let mut loops = LoopPass {
			rehearsing: self.loops.rehearsing,
			..LoopPass::default()
		};
		std::mem::swap(&mut self.loops, &mut loops);
		let value = self.lambda_body(outer, index, expected, infer_result);
		self.loops = loops;
		value
	}

	fn lambda_body(
		&mut self,
		outer: &mut Body<'tree>,
		index: usize,
		expected: Option<&FunctionType>,
		infer_result: bool,
	) -> Option<Value> {
		let span = self.span(index);
		let signature = syntax::signature(self.tree, index)
			.map_err(|(later, span)| self.later(later, span))
			.ok()?;
		let mut body = Body::new(ReturnRule::NotWritten);
		let parameters = self.lambda_parameters(&mut body, signature.parameters, expected, span)?;
		let result = match signature.result_type {
			Some(written) => {
				let ty = self.written_type(written, true)?;
				Some(self.success_type(ty, self.span(written))?)
			}
			None if infer_result => None,
			None => expected.map(|ty| ty.result),
		};
		let state = result.map_or(ResultState::Pending, ResultState::Known);
		if let Some(result) = result {
			body.return_rule = ReturnRule::Written(result);
		}
		body.declared_errors = match signature.errors {
			Some(written) => Some(self.declared_errors(written)?),
			None => None,
		};
		let contract = if let Some(expected) = expected
			&& signature.preconditions.is_empty()
			&& signature.postconditions.is_empty()
			&& parameters == expected.parameters
			&& result == Some(expected.result)
		{
			let inputs = expected.inputs(&body, 0);
			expected.contract.assume(&mut body, &inputs);
			expected.contract.clone()
		} else {
			self.signature_contract(
				&mut body,
				state,
				signature.preconditions,
				signature.postconditions,
			)?
		};
		body.lambda = Some(Box::new((parameters.len(), contract.clone())));
		self.enclose(&mut body, outer, index);
		let wants = match result {
			Some(Type::Void) => Wants::Discard,
			Some(ty) if ty.has_values() => Wants::Result(ty),
			_ => Wants::Any,
		};
		let bindings = self.parameter_bindings(&mut body, signature.parameters, &[])?;
		let mut block = statements::function_body(self, &mut body, signature.body, wants)?;
		block.block.statements.splice(..0, bindings);
		let result = self.body_result(&body, signature.body, state, wants, Some(&block))?;
		let errors = self.exact_errors("lambda", &body, signature.errors)?;
		self.report_unused(&body);
		let captures = captures(&body, outer, span);
		let checked = checked_body(body, block.block)?;
		let function = self.generated_function("lambda", span, parameters.len(), result, checked);
		let ty = self.types.function_type(FunctionType {
			parameters,
			result,
			errors,
			contract,
		});
		Some(Value::new(
			ExpressionKind::Closure(function, captures),
			ty,
			span,
		))
	}

	fn lambda_parameters(
		&mut self,
		body: &mut Body<'tree>,
		written: &[usize],
		expected: Option<&FunctionType>,
		span: SourceSpan,
	) -> Option<Vec<Type>> {
		let mut parameters = Vec::new();
		for (position, &index) in written.iter().enumerate() {
			let offered = expected.and_then(|ty| ty.parameters.get(position)).copied();
			if expected.is_some() && offered.is_none() {
				self.error(
					codes::EXTRA_LAMBDA_PARAMETER,
					"This function receives fewer arguments. Remove this parameter",
					self.span(index),
				);
				return None;
			}
			let (name, ty) = match syntax::parameter(self.tree, index) {
				Parameter::Typed {
					name,
					type_expression,
					default: None,
				} => (name, self.written_type(type_expression, false)?),
				Parameter::Destructured {
					type_expression, ..
				}
				| Parameter::Anonymous(type_expression) => {
					parameters.push(self.pattern_parameter(body, index, type_expression)?);
					continue;
				}
				Parameter::Untyped(name) => {
					let Some(ty) = offered else {
						self.error(
							codes::UNTYPED_PARAMETER,
							"Write this parameter's type or supply a function type",
							name.span(),
						);
						return None;
					};
					(name, ty)
				}
				Parameter::Typed { .. } => {
					self.later(later("a default in a lambda", 2), self.span(index));
					return None;
				}
				Parameter::Later(later) => {
					self.later(later, self.span(index));
					return None;
				}
				Parameter::Invalid => return None,
			};
			self.declare(body, name, LocalKind::Parameter, Some(ty))?;
			parameters.push(ty);
		}
		if let Some(expected) = expected {
			for &ty in &expected.parameters[parameters.len()..] {
				let local = body
					.declare("", span, LocalKind::Parameter, Some(ty))
					.ok()?;
				body.mark_read(local);
				parameters.push(ty);
			}
		}
		Some(parameters)
	}

	/// Resolve candidates in the enclosing lexical scope. Only reads in
	/// the checked body become captures, so shadowing does not copy a value.
	fn enclose(&self, body: &mut Body<'tree>, outer: &Body<'tree>, root: usize) {
		body.open_scope();
		let mut pending = vec![root];
		while let Some(index) = pending.pop() {
			let node = syntax::node(self.tree, index);
			if let Node::Identifier { name } = node {
				let text = self.text(*name);
				if body.lookup(text).is_none()
					&& let Some(local) = outer.lookup(text)
					&& let Some(state) = outer.local(local)
					&& let Some(ty) = state.value_type
					&& let Ok(inner) =
						body.declare(text, name.span(), LocalKind::Parameter, Some(ty))
				{
					body.locals[inner.0 as usize].capture_from = Some(local);
				}
			}
			pending.extend(node.children());
		}
		body.enclose();
	}
}

fn captures(body: &Body, outer: &mut Body, span: SourceSpan) -> Vec<Expression> {
	body.locals
		.iter()
		.filter(|local| local.is_read)
		.filter_map(|local| {
			let source = local.capture_from?;
			outer.mark_read(source);
			Some(Value::new(ExpressionKind::Local(source), local.value_type?, span).expression)
		})
		.collect()
}
