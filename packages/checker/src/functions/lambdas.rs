//! Anonymous functions use the expected parameters and contract. Each nested
//! body has independent flow facts, errors and loop exits.

use fa_parser::{Name, SourceSpan};

use super::{DefaultArgument, LocalDeclaration, LocalFunction, ResultState};
use crate::access::Captures;
use crate::check::{Checker, checked_body};
use crate::checked::{Expression, ExpressionKind, FunctionType, LocalId, Statement, Type};
use crate::codes;
use crate::scopes::{Body, LocalKind, LoopPass, ReturnRule};
use crate::statements;
use crate::syntax::{self, Parameter};
use crate::values::{Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	pub fn local_function(
		&mut self,
		outer: &mut Body<'tree>,
		index: usize,
		name: Name,
	) -> Option<(Statement, Effects)> {
		if !syntax::function_generics(self.tree, index).is_empty() {
			return self.generic_local(outer, index, name);
		}
		let mut declaration = LocalDeclaration::default();
		let mut alias = None;
		let value = self.nested(self.span(index), 1, |checker| {
			if let Some((annotation, expression)) = syntax::function_expression(checker.tree, index)
			{
				if annotation.is_none()
					&& let syntax::View::Name(source) = syntax::view(checker.tree, expression)
					&& let Some(local) = outer.lookup(checker.text(source))
					&& let Some(original) = &outer.local(local)?.local_function
				{
					// A rename stores the closure as declared. Adapt it to
					// its public type only when the alias is used as a value.
					declaration.function = Some((**original).clone());
					outer.store_function(local);
					return checker.local_value(outer, local, source.span());
				}
				let wants = match annotation {
					Some(written) => Wants::Type(checker.written_in(outer, written, false)?),
					None => Wants::Value,
				};
				let value = checker.value(outer, expression, wants)?;
				if !matches!(value.value_type(), Type::Function(_)) {
					checker.error(
						codes::TYPE_MISMATCH,
						"A function declaration requires a function value",
						value.span(),
					);
					return None;
				}
				if annotation.is_none()
					&& matches!(
						syntax::view(checker.tree, expression),
						syntax::View::Name(_) | syntax::View::Access(_)
					)
					&& let ExpressionKind::Closure(id, captures) = &value.expression.kind
					&& captures.is_empty()
					&& checker
						.functions
						.get(id.0 as usize)
						.is_some_and(|entry| entry.signature.is_some())
				{
					alias = Some(*id);
				}
				Some(value)
			} else {
				let value =
					checker.with_declaration(outer, index, None, false, &mut declaration)?;
				let function = declaration.function.as_mut()?;
				if function.instances.is_none() && function.borrowed.contains(&true) {
					function.instances = Some(checker.reserve_local(outer, index, name));
				}
				Some(value)
			}
		});
		let local = self.declare(
			outer,
			name,
			LocalKind::Let,
			value.as_ref().map(Value::value_type),
		)?;
		let value = value?;
		let public = declaration.function.unwrap_or_else(|| LocalFunction {
			alias,
			public: value.value_type(),
			defaults: Vec::new(),
			borrowed: Vec::new(),
			writes: outer.access.captures.called(&value.expression),
			instances: None,
		});
		bind_function(outer, local, public, &value.expression)?;
		Some(statements::initialize(self, outer, local, value, None))
	}

	pub fn lambda(
		&mut self,
		outer: &mut Body<'tree>,
		index: usize,
		expected: Option<&FunctionType>,
		infer_result: bool,
	) -> Option<Value> {
		if !syntax::function_generics(self.tree, index).is_empty() {
			let Some(expected) = expected else {
				self.generic_storage(index);
				return None;
			};
			return self.generic_lambda(outer, index, expected, infer_result);
		}
		let declaration = &mut LocalDeclaration::default();
		self.with_declaration(outer, index, expected, infer_result, declaration)
	}

	pub(crate) fn with_declaration(
		&mut self,
		outer: &mut Body<'tree>,
		index: usize,
		expected: Option<&FunctionType>,
		infer_result: bool,
		declaration: &mut LocalDeclaration,
	) -> Option<Value> {
		let recursive = match syntax::view(self.tree, index) {
			syntax::View::Function { name, .. } => {
				Some(name).filter(|&name| self.mentions(index, self.text(name)))
			}
			_ => None,
		};
		if let Some(name) = recursive
			&& declaration.instances.is_none()
		{
			declaration.instances = Some(self.reserve_local(outer, index, name));
		}
		let mut loops = LoopPass {
			rehearsing: self.loops.rehearsing,
			..LoopPass::default()
		};
		std::mem::swap(&mut self.loops, &mut loops);
		// Its contract and control flow are local, but its result can depend
		// on a call back into the enclosing declaration during inference.
		if recursive.is_some() {
			self.rehearse_local(outer, index, expected, declaration);
		}
		let value = self.lambda_body(outer, index, expected, infer_result, declaration);
		self.loops = loops;
		value
	}

	pub(super) fn lambda_body(
		&mut self,
		outer: &mut Body<'tree>,
		index: usize,
		expected: Option<&FunctionType>,
		infer_result: bool,
		declaration: &mut LocalDeclaration,
	) -> Option<Value> {
		let span = self.span(index);
		let known = declaration.function.take();
		let signature = self.arrow_signature(index)?;
		let name = match syntax::view(self.tree, index) {
			syntax::View::Function { name, .. } => Some(name),
			_ => None,
		};
		let named_block = name.is_some()
			&& matches!(
				syntax::view(self.tree, signature.body),
				syntax::View::Block(_)
			);
		let mut body = Body::new(ReturnRule::NotWritten);
		body.facts = outer.facts.enclosed();
		let variadic = self.check_variadic(signature.parameters)?;
		let mut parameters =
			self.lambda_parameters(&mut body, signature.parameters, expected, span)?;
		// An instance of a declared function has callbacks with more effects.
		let instance = expected.filter(|_| name.is_some());
		let types = instance.map_or(&parameters, |instance| &instance.parameters);
		let defaults = self.local_defaults(&mut body, outer, signature.parameters, name, types)?;
		if let Some(instance) = instance {
			parameters.clone_from(&instance.parameters);
			for (state, &ty) in body.locals.iter_mut().zip(&parameters) {
				state.value_type = Some(ty);
			}
		}
		body.access.parameters = parameters.len();
		if variadic {
			body.access.variadic = Some(LocalId((parameters.len() - 1) as u32));
		}
		self.dependent_parameters(&mut body, signature.parameters)?;
		self.declare_requirements(&mut body, &signature.requirements)?;
		let result = match signature.result_type {
			Some(written) => {
				let ty = self.return_type(&mut body, written)?;
				Some(self.success_type(ty, self.span(written))?)
			}
			None if named_block => Some(Type::Void),
			None if infer_result => None,
			None => expected.map(|ty| ty.result),
		};
		let state = result.map_or(ResultState::Pending, ResultState::Known);
		if let Some(result) = result {
			body.return_rule = ReturnRule::Written(result);
		}
		body.declared_errors = match signature.errors {
			Some(written) => Some(self.declared_errors(written)?),
			None if named_block => Some(Type::Never),
			None => None,
		};
		if signature.mutations.is_empty()
			&& signature.invalidations.is_empty()
			&& body.access.interface.dependencies.is_empty()
			&& expected.is_some()
			&& name.is_none()
		{
			body.access.infer = outer.access.captures.borrowed == Some(index);
			body.access.infer_requirements = body.access.infer
				|| !matches!(
					syntax::view(self.tree, signature.body),
					syntax::View::Block(_)
				);
			body.access.interface = (*expected?.contract.access).clone();
			self.wrapper_dependencies(&mut body, span)?;
			if signature.requirements.is_empty() {
				self.wrapper_requirements(&mut body, &expected?.contract.access, span)?;
			}
			for (i, state) in body.locals.iter_mut().take(parameters.len()).enumerate() {
				if body.access.infer || body.access.interface.mutates(i) {
					state.kind = LocalKind::Mutable;
				}
			}
		} else {
			let infer = instance.is_some()
				|| !matches!(
					syntax::view(self.tree, signature.body),
					syntax::View::Block(_)
				) && signature.postconditions.is_empty();
			self.declare_access(
				&mut body,
				parameters.len(),
				&signature.mutations,
				&signature.invalidations,
				infer,
			)?;
		}
		let mut contract = if let Some(expected) = expected
			&& name.is_none()
			&& signature.preconditions.is_empty()
			&& signature.postconditions.is_empty()
			&& parameters == expected.parameters
			&& result == Some(expected.result)
		{
			let inputs = expected.inputs(&mut body, 0)?;
			expected.contract.assume(&mut body, &inputs);
			expected.contract.record_entry(&mut body)?;
			expected.contract.clone()
		} else {
			self.signature_contract(
				&mut body,
				state,
				signature.preconditions,
				signature.postconditions,
			)?
		};
		let names = FunctionType::parameter_names(&body.locals[..parameters.len()]);
		body.lambda = Some(Box::new((parameters.len(), contract.clone())));
		// Put the declaration itself outside the parameter scope. A read of
		// it needs a known signature even while this body is being checked.
		body.open_scope();
		let own = if let Some(name) = name {
			let ty = result.map(|result| {
				self.types.function_type(FunctionType {
					prints_arguments: false,
					variadic,
					names: names.clone(),
					parameters: parameters.clone(),
					result,
					errors: body.declared_errors.unwrap_or(Type::Never),
					contract: contract.clone(),
				})
			});
			let public = known.or_else(|| {
				Some(LocalFunction {
					alias: None,
					public: ty?,
					defaults: defaults.clone(),
					borrowed: parameters
						.iter()
						.map(|ty| matches!(ty, Type::Function(_)))
						.collect(),
					writes: Vec::new(),
					instances: declaration.instances.clone(),
				})
			});
			let ty = public.as_ref().map(|local| local.implementation_type(self));
			let id = body
				.declare(self.text(name), name.span(), LocalKind::Let, ty)
				.ok()?;
			let state = &mut body.locals[id.0 as usize];
			state.local_function = public.map(Box::new);
			state.direct_function = true;
			Some(id)
		} else {
			None
		};
		let escapes = name.is_none() && outer.access.captures.borrowed != Some(index);
		self.enclose(&mut body, outer, index, escapes);
		if !escapes {
			self.share_environment(&mut body, outer, 0)?;
		}
		if let Some(own) = own {
			self.share_recursion(&mut body, outer, own)?;
		}
		body.enclose();
		let wants = match result {
			Some(Type::Void) => Wants::Discard,
			Some(ty) if ty.has_values() => Wants::Result(ty),
			_ => Wants::Any,
		};
		let (bindings, block) = within(outer, &mut body, |body| {
			let bindings = self.parameter_bindings(body, signature.parameters, &defaults)?;
			let block = statements::function_body(self, body, signature.body, wants);
			Some((bindings, block))
		})?;
		let recursive = own.filter(|id| body.locals[id.0 as usize].is_read);
		if recursive.is_some()
			&& (result.is_none() || (body.errors != Type::Never && body.declared_errors.is_none()))
		{
			self.error(
				codes::RECURSION_WITHOUT_TYPE,
				"Write the result and any errors of this recursive function",
				span,
			);
			return None;
		}
		if let Some(id) = own {
			body.mark_read(id);
			body.locals[id.0 as usize]
				.value_type
				.get_or_insert(Type::Never);
		}
		let mut block = block?;
		block.block.statements.splice(..0, bindings);
		let result = self.body_result(&body, signature.body, state, wants, Some(&block))?;
		let label = name.map(|n| self.text(n)).unwrap_or("lambda");
		let errors = self.exact_errors(label, &body, signature.errors)?;
		self.report_unused(&body);
		let borrowed = name.is_some() || outer.access.captures.borrowed == Some(index);
		let captures = captures(&body, outer, borrowed, span);
		for capture in &captures {
			if let ExpressionKind::Local(local) = capture.kind {
				if outer.facts.references.movable(local) {
					self.error(
						codes::CAPTURED_MUTABLE_REFERENCE,
						"A closure cannot capture a `mutable use` binding. Pass the selected value as an argument",
						span,
					);
					return None;
				}
				if escapes && let Some(code) = outer.facts.references.module_risk(outer, local) {
					self.error(
						code,
						"This closure may outlive the selected module element. Obtain it inside the closure",
						span,
					);
					return None;
				}
				if escapes {
					self.reject_captured_writes(&outer.access.captures.changes(local));
				}
				self.check_reference(outer, local, span)?;
			}
		}
		DefaultArgument::store_callbacks(&defaults, &mut body);
		let borrowed = body.locals[..parameters.len()]
			.iter()
			.map(|state| state.direct_function)
			.collect();
		let writes = Captures::outward(&body, outer);
		if escapes {
			self.reject_captured_writes(&writes);
		}
		*contract.access = body.access.interface.clone();
		let mut checked = checked_body(body, block.block)?;
		for (i, default) in defaults.iter().enumerate() {
			if let Some(DefaultArgument::Entry(default)) = default {
				checked.locals[i].value_type = default.incoming;
			}
		}
		let function = self.generated_function(label, span, parameters.len(), result, checked);
		outer.access.captures.register(function, writes.clone());
		let ty = self.types.function_type(FunctionType {
			prints_arguments: false,
			variadic,
			names,
			parameters,
			result,
			errors,
			contract,
		});
		let ty = if name.is_some() {
			let local = LocalFunction {
				alias: None,
				public: ty,
				borrowed,
				writes,
				instances: declaration.instances.clone(),
				defaults,
			};
			let ty = local.implementation_type(self);
			declaration.function = Some(local);
			ty
		} else {
			ty
		};
		// Rebuild a recursive reference from this invocation's captures.
		// It has no cycle of stored values and takes no extra argument.
		if let Some(local) = recursive
			&& self.loops.rehearsing.is_none()
		{
			let checked = &mut self
				.functions
				.get_mut(function.0 as usize)?
				.checked
				.as_mut()?
				.body;
			let inputs = checked
				.locals
				.iter()
				.enumerate()
				.filter(|(_, l)| l.is_capture)
				.map(|(i, l)| {
					Value::new(ExpressionKind::Local(LocalId(i as u32)), l.value_type, span)
						.expression
				})
				.collect();
			let value = Value::new(ExpressionKind::Closure(function, inputs), ty, span);
			checked.block.statements.insert(
				0,
				Statement::Declare {
					local,
					value: value.expression,
				},
			);
		}
		Some(Value::new(
			ExpressionKind::Closure(function, captures),
			ty,
			span,
		))
	}

	/// The caller lends a place that a default names. The function runs any other default.
	fn local_defaults(
		&mut self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
		parameters: &'tree [usize],
		name: Option<Name>,
		types: &[Type],
	) -> Option<Vec<Option<DefaultArgument>>> {
		let mut defaults = Vec::with_capacity(parameters.len());
		for (position, &index) in parameters.iter().enumerate() {
			let Parameter::Typed {
				default: Some(expression),
				..
			} = syntax::parameter(self.tree, index)
			else {
				defaults.push(None);
				continue;
			};
			if name.is_none() {
				self.error(
					codes::FUNCTION_TYPE_DEFAULT,
					"Only a named function declaration can give a parameter a default",
					self.span(expression),
				);
				return None;
			}
			let captures = self.names(expression).into_iter().any(|name| {
				let text = self.text(name);
				let parameter = body
					.lookup(text)
					.filter(|&local| (local.0 as usize) < position);
				let around = outer.lookup(text).filter(|&local| !outer.is_module(local));
				parameter.is_none() && around.is_some()
			});
			let pending = &parameters[position..];
			let named = if captures {
				None
			} else {
				let written = body.local(LocalId(position as u32))?.value_type?;
				self.named_default(body, &defaults, pending, expression, written)
			};
			defaults.push(Some(match named {
				Some(place) => place,
				None => self.optional_input(None, index, types[position])?,
			}));
		}
		Some(defaults)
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
			let (name, ty) = match self.definition_parameter(index, false)? {
				Parameter::Typed {
					name,
					type_expression,
					..
				} => {
					let ty = self.parameter_type(body, type_expression)?;
					(name, self.formal_type(index, ty))
				}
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
				Parameter::MissingType => {
					self.untyped_pattern(index);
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
}

/// The code of a nested body can need a local that the body around it did not have yet.
fn within<'tree, T>(
	outer: &mut Body<'tree>,
	body: &mut Body<'tree>,
	check: impl FnOnce(&mut Body<'tree>) -> T,
) -> T {
	let around = std::mem::replace(outer, Body::new(ReturnRule::NotWritten));
	body.outer = Some(Box::new(around));
	let result = check(body);
	*outer = *body.outer.take().expect("the body around");
	result
}

/// The local calls what it captures and changes it, where the function is called.
pub(crate) fn bind_function(
	outer: &mut Body,
	local: LocalId,
	declaration: LocalFunction,
	value: &Expression,
) -> Option<()> {
	outer
		.access
		.captures
		.share(local, declaration.writes.clone());
	let state = &mut outer.locals[local.0 as usize];
	state.local_function = Some(Box::new(declaration));
	state.direct_function = value.is_direct_closure();
	let ExpressionKind::Closure(_, captures) = &value.kind else {
		return Some(());
	};
	let sources = captures.iter().filter_map(|capture| match capture.kind {
		ExpressionKind::Local(source) => Some(source),
		_ => None,
	});
	let functions = sources
		.clone()
		.filter(|&source| outer.locals[source.0 as usize].direct_function)
		.collect();
	outer.captured_functions.insert(local, functions);
	if !outer.local(local)?.direct_function {
		outer.store_captures(local);
		return Some(());
	}
	let mut borrowed = Vec::new();
	for source in sources {
		borrowed.push(source);
		if outer.local(source)?.direct_function
			&& let Some(nested) = outer.borrowed_captures.get(&source)
		{
			borrowed.extend_from_slice(nested);
		}
	}
	if !borrowed.is_empty() {
		borrowed.sort_unstable();
		borrowed.dedup();
		outer.borrowed_captures.insert(local, borrowed);
	}
	Some(())
}

/// The environment of a function. What it calls stays borrowed until the
/// function itself is stored.
fn captures(body: &Body, outer: &mut Body, borrowed: bool, span: SourceSpan) -> Vec<Expression> {
	body.locals
		.iter()
		.filter(|local| local.is_read)
		.filter_map(|local| {
			let source = local.capture_from?;
			outer.mark_read(source);
			if !local.direct_function {
				outer.store_function(source);
			} else if !borrowed {
				outer.store_capture(source);
			}
			Some(Value::new(ExpressionKind::Local(source), local.value_type?, span).expression)
		})
		.collect()
}
