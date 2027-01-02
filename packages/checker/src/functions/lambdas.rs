//! Anonymous functions use the expected parameters and contract. Each nested
//! body has independent flow facts, errors and loop exits.

use fa_parser::{Name, SourceSpan};

use super::{DefaultArgument, LocalDeclaration, LocalFunction, ResultState};
use crate::access::{Captures, NamedPlace};
use crate::check::{Checker, checked_body};
use crate::checked::{Expression, ExpressionKind, Field, FunctionType, LocalId, Statement, Type};
use crate::codes;
use crate::scopes::{Body, LocalKind, LocalState, LoopPass, ReturnRule};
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
				let value = checker.with_declaration(outer, index, None, None, &mut declaration)?;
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
		let public = (declaration.function)
			.unwrap_or_else(|| LocalFunction::held(outer, &value.expression, alias));
		bind_function(outer, local, public, &value.expression)?;
		Some(statements::initialize(self, outer, local, value, None))
	}

	/// `inferred` is what the body wants when its result type is not that of `expected`.
	pub fn lambda(
		&mut self,
		outer: &mut Body<'tree>,
		index: usize,
		expected: Option<&FunctionType>,
		inferred: Option<Wants>,
	) -> Option<Value> {
		if !syntax::function_generics(self.tree, index).is_empty() {
			let Some(expected) = expected else {
				self.generic_storage(index);
				return None;
			};
			return self.generic_lambda(outer, index, expected, inferred);
		}
		let declaration = &mut LocalDeclaration::default();
		self.with_declaration(outer, index, expected, inferred, declaration)
	}

	pub(crate) fn with_declaration(
		&mut self,
		outer: &mut Body<'tree>,
		index: usize,
		expected: Option<&FunctionType>,
		inferred: Option<Wants>,
		declaration: &mut LocalDeclaration,
	) -> Option<Value> {
		let recursive = match syntax::view(self.tree, index) {
			syntax::View::Function { name, .. } => Some(name).filter(|&name| {
				declaration.default.is_none() && self.mentions(index, self.text(name))
			}),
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
		let scope = self.modules.current;
		if declaration.property.is_none()
			&& let Some(signature) = syntax::specialized_signature(self.tree, index)
		{
			self.see_around(outer, &signature.written(), self.span(index));
		}
		// Its contract and control flow are local, but its result can depend
		// on a call back into the enclosing declaration during inference.
		if recursive.is_some() {
			self.rehearse_local(outer, index, expected, declaration);
		}
		let value = self.lambda_body(outer, index, expected, inferred, declaration);
		self.modules.current = scope;
		self.loops = loops;
		value
	}

	pub(super) fn lambda_body(
		&mut self,
		outer: &mut Body<'tree>,
		index: usize,
		expected: Option<&FunctionType>,
		inferred: Option<Wants>,
		declaration: &mut LocalDeclaration,
	) -> Option<Value> {
		let span = self.span(index);
		let known = declaration.function.take();
		let is_property = declaration.property.is_some();
		let writes_place = declaration.property == Some(super::PropertyCode::Writes);
		let mut signature = match is_property {
			true => syntax::Signature::of_body(index),
			false => self.arrow_signature(index)?,
		};
		let mut pending: &[usize] = &[];
		if let Some(parameter) = declaration.default {
			(signature, pending) = self.default_signature(signature, parameter)?;
		}
		let name = match syntax::view(self.tree, index) {
			syntax::View::Function { name, .. } => Some(name),
			_ => None,
		};
		let is_started =
			!is_property && matches!(syntax::view(self.tree, index), syntax::View::Do(_));
		let is_lent = name.is_none() && expected.is_some_and(|expected| expected.is_lent);
		let named_block = name.is_some()
			&& matches!(
				syntax::view(self.tree, signature.body),
				syntax::View::Block(_)
			);
		let mut body = Body::new(ReturnRule::NotWritten);
		body.is_lent = is_lent;
		body.is_async = signature.is_async || expected.is_some_and(|expected| expected.is_async);
		body.facts = outer.facts.enclosed();
		body.pending_parameters = pending;
		let variadic = self.check_variadic(signature.parameters)?;
		// An instance of a declared function has callbacks with more effects.
		let instance = expected.filter(|_| name.is_some());
		let (mut parameters, defaults) = self.lambda_parameters(
			(&mut body, outer),
			(index, name),
			signature.parameters,
			expected,
			declaration,
		)?;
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
			None if inferred.is_some() => None,
			None => expected.map(|ty| ty.result),
		};
		let state = result.map_or(ResultState::Pending, ResultState::Known);
		body.return_rule = match (syntax::view(self.tree, index), result) {
			_ if writes_place => ReturnRule::Written(Type::Void),
			_ if is_property => ReturnRule::Property,
			(syntax::View::Watch | syntax::View::Mount, _) => ReturnRule::Watch,
			(syntax::View::Declaration { .. }, _) => ReturnRule::Derived,
			(_, Some(result)) => ReturnRule::Written(result),
			_ => ReturnRule::NotWritten,
		};
		let observes = body.return_rule.observes();
		let cleanup = match body.return_rule {
			ReturnRule::Watch => syntax::cleanup(self.tree, signature.body),
			_ => None,
		};
		body.access.cleanup = cleanup.map(|cleanup| (cleanup, declaration.ends_seen));
		let ends_watch = outer
			.access
			.cleanup
			.filter(|(cleanup, _)| *cleanup == index);
		body.declared_errors = match signature.errors {
			Some(written) => Some(self.declared_errors(written)?),
			None if named_block || observes => Some(Type::Never),
			None => None,
		};
		if signature.mutations.is_empty()
			&& signature.invalidations.is_empty()
			&& body.access.interface.dependencies.is_empty()
			&& expected.is_some()
			&& name.is_none()
		{
			// The code around a `start do` runs its effects.
			body.access.infer = is_started || outer.access.captures.borrowed == Some(index);
			body.access.infer_requirements = body.access.infer
				|| !matches!(
					syntax::view(self.tree, signature.body),
					syntax::View::Block(_)
				);
			body.access.infer |= ends_watch.is_some();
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
			let access = expected.map(|expected| &*expected.contract.access);
			self.declare_taken(&mut body, signature.parameters, access);
			self.declare_access(
				&mut body,
				parameters.len(),
				&signature.mutations,
				&signature.invalidations,
				infer,
			)?;
			// The code around it reads its body first.
			body.access.infer_unwritten = true;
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
				self.add_signature(FunctionType {
					is_async: body.is_async,
					prints_arguments: false,
					is_lent: false,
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
					followed: Vec::new(),
					given: Vec::new(),
					code: None,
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
			state.in_component = outer.declares_for_component();
			Some(id)
		} else {
			None
		};
		let is_kept = name.is_none() && outer.access.captures.borrowed != Some(index);
		let escapes = is_kept && !is_lent;
		if ends_watch.is_some() {
			self.keep_reactive_values(&mut body, outer, index)?;
		}
		self.enclose(&mut body, outer, index, escapes);
		// The instance is gone when a cleanup function runs: no one ends the tasks that it starts.
		if ends_watch.is_none() {
			self.enclose_instance(&mut body, outer, index, escapes);
		}
		if !escapes {
			self.share_environment(&mut body, outer, 0)?;
		}
		if let Some(own) = own {
			self.share_recursion(&mut body, outer, own)?;
		}
		body.enclose();
		let element = match escapes {
			true => None,
			false => self.name_element(&mut body, outer, (index, signature.parameters))?,
		};
		let wants = match result {
			Some(Type::Void) => Wants::Discard,
			Some(_) if body.return_rule == ReturnRule::Watch && cleanup.is_none() => Wants::Discard,
			Some(ty) if ty.has_values() => Wants::Result(ty),
			Some(_) => Wants::Any,
			None => inferred.unwrap_or(Wants::Any),
		};
		let (bindings, block) = within(outer, &mut body, |body| {
			let bindings = self.parameter_bindings(body, signature.parameters, &defaults)?;
			let block = match writes_place {
				true => statements::place_written(self, body, signature.body, LocalId(0)),
				false => statements::function_body(self, body, signature.body, wants),
			};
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
		(block.block.statements).splice(..0, element.into_iter().chain(bindings));
		if body.return_rule == ReturnRule::Watch {
			self.without_cleanup(&mut body, &mut block, self.end_of(signature.body))?;
		}
		let result = self.body_result(&body, signature.body, state, wants, Some(&block))?;
		let label = match body.return_rule {
			ReturnRule::Watch => "watch",
			ReturnRule::Derived => "derived",
			ReturnRule::Property => "property",
			_ => name.map_or("lambda", |name| self.text(name)),
		};
		let errors = self.exact_errors(label, &body, signature.errors)?;
		if declaration.default.is_none() {
			self.report_unused(&body);
		}
		let captures = captures(&body, outer, !escapes, span);
		let followed = self.follow_captures(&body, outer);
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
				if (escapes || is_started)
					&& let Some(code) = outer.facts.references.module_risk(outer, local)
				{
					self.error(
						code,
						"The selected module element may change before this code ends. Obtain it inside the code",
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
		let captures = match observes || is_lent {
			true => self.observed(&body, outer, captures)?,
			false => captures,
		};
		if is_lent {
			self.lend_places(&mut body, outer);
		}
		DefaultArgument::store_callbacks(&defaults, &mut body);
		let borrowed = body.locals[..parameters.len()]
			.iter()
			.map(|state| state.direct_function)
			.collect();
		let writes = Captures::outward(&body, outer);
		let given = body.given_places();
		if let Some((_, is_seen)) = ends_watch {
			body.access.stored_code.is_cleanup = true;
			self.reject_cleanup_writes(outer, &writes);
			self.cleanup_changes(outer, &body, is_seen, span)?;
		} else {
			if escapes {
				self.reject_captured_writes(&writes);
			}
			*contract.access = body.access.interface.clone();
		}
		let is_async = body.is_async;
		let gives_fresh = self.gives_fresh(&body, &block.block);
		let mut checked = checked_body(body, block.block)?;
		checked.gives_fresh = gives_fresh;
		for (i, default) in defaults.iter().enumerate() {
			if let Some(DefaultArgument::Entry(default)) = default {
				checked.locals[i].value_type = default.incoming;
			}
		}
		let function = self.generated_function(label, span, parameters.len(), result, checked);
		outer.access.captures.register(function, writes.clone());
		let ty = self.add_signature(FunctionType {
			is_async,
			prints_arguments: false,
			is_lent,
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
				followed,
				given,
				code: Some(function),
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
		let value = Value::new(ExpressionKind::Closure(function, captures), ty, span);
		if escapes {
			self.kept_closure(outer, &value.expression, ends_watch.is_some(), |_| false);
		}
		if is_lent && !is_property && result.has_values() {
			self.gives_value(outer, &value)?;
		}
		Some(value)
	}

	/// The caller gives this default too. It lends a place or a lambda that is around the
	/// function, and calls a closure for another value that reads what is there.
	fn local_default(
		&mut self,
		(body, outer): (&mut Body<'tree>, &mut Body<'tree>),
		(parameters, defaults): (&'tree [usize], &[Option<DefaultArgument>]),
		(function, name): (usize, Option<Name>),
		declaration: &mut LocalDeclaration,
		(default, ty): (usize, Type),
	) -> Option<Option<DefaultArgument>> {
		let span = self.span(default);
		let Some(name) = name else {
			self.error(
				codes::FUNCTION_TYPE_DEFAULT,
				"Only a named function declaration can give a parameter a default",
				span,
			);
			return None;
		};
		let earlier = &parameters[..defaults.len()];
		// Its own closure would hold itself.
		if self.mentions(default, self.text(name)) {
			return Some(None);
		}
		// A lambda reads its own parameters under these names.
		let own = syntax::lambda_names(self.tree, default);
		let (inside, around): (Vec<_>, Vec<_>) = syntax::identifiers(self.tree, default)
			.into_iter()
			.map(|name| self.text(name))
			.filter(|text| own.iter().all(|&name| self.text(name) != *text))
			.partition(|text| self.names_parameter(body, earlier, text));
		let captures: Vec<_> = (around.iter())
			.filter_map(|text| outer.lookup(text))
			.filter(|&local| !outer.is_module(local))
			.collect();
		if captures.is_empty() {
			return self.caller_default(None, body, (parameters, defaults), default, ty);
		}
		let mut instances = (declaration.instances)
			.get_or_insert_with(|| self.reserve_local(outer, function, name))
			.clone();
		let mut lent = instances.clone();
		lent.select(default, Some(ty));
		if let Some(place) = self.captured_place(outer, &lent, default, ty) {
			return Some(Some(DefaultArgument::Place(place)));
		}
		// It runs like a lambda written in the call, which reads the current values around it.
		let is_lent = syntax::lambda(self.tree, default) && self.types.is_callback(ty);
		if is_lent && inside.is_empty() {
			self.default_closure(&lent, span)?;
			return Some(Some(DefaultArgument::Place(NamedPlace::around(lent))));
		}
		let mut captures = captures.iter().map(|local| &outer.locals[local.0 as usize]);
		if is_lent && captures.any(|state| state.kind.is_mutable()) {
			self.error(
				codes::CAPTURE_WRITE,
				"This closure reads a parameter and a value that can change around the function. Give it in each call",
				span,
			);
			return None;
		}
		if self.waits((default, ty), earlier, defaults) {
			return Some(None);
		}
		instances.select(parameters[defaults.len()], None);
		let closure = self.default_closure(&instances, span)?;
		let signature = self.types.function(closure.interface()).clone();
		body.errors = self.types.union([body.errors, signature.errors]);
		body.access
			.default_changes(&signature.contract.access, span);
		for (position, &ty) in signature.parameters.iter().enumerate() {
			if self.types.is_callback(ty) && !closure.borrows(position) {
				body.store_function(LocalId(position as u32));
			}
		}
		Some(Some(DefaultArgument::Closure(instances)))
	}

	/// Whether a parameter has this name, or a part of its pattern.
	fn names_parameter(&self, body: &Body, parameters: &[usize], text: &str) -> bool {
		let is_part = |(&parameter, state): (&usize, &LocalState)| match (
			syntax::parameter(self.tree, parameter),
			state.value_type,
		) {
			(Parameter::Destructured { pattern, .. }, _) => {
				let names = syntax::binding_names(self.tree, pattern);
				names.into_iter().any(|name| self.text(name) == text)
			}
			(Parameter::Anonymous(_), Some(Type::Object(id))) => {
				Field::find(self.types.fields(id), text).is_some()
			}
			_ => false,
		};
		body.lookup(text).is_some() || parameters.iter().zip(&body.locals).any(is_part)
	}

	/// The closure of a default is a function of the parameters before it. It can't read the
	/// others.
	fn default_signature(
		&self,
		written: syntax::Signature<'tree>,
		parameter: usize,
	) -> Option<(syntax::Signature<'tree>, &'tree [usize])> {
		let position = written.parameters.iter().position(|&p| p == parameter)?;
		let (parameters, pending) = written.parameters.split_at(position);
		let Parameter::Typed {
			type_expression,
			default: Some(body),
			..
		} = syntax::parameter(self.tree, parameter)
		else {
			return None;
		};
		let signature = syntax::Signature {
			parameters,
			result_type: Some(type_expression),
			..syntax::Signature::of_body(body)
		};
		Some((signature, pending))
	}

	fn lambda_parameters(
		&mut self,
		(body, outer): (&mut Body<'tree>, &mut Body<'tree>),
		function: (usize, Option<Name>),
		written: &'tree [usize],
		expected: Option<&FunctionType>,
		declaration: &mut LocalDeclaration,
	) -> Option<(Vec<Type>, Vec<Option<DefaultArgument>>)> {
		let span = self.span(function.0);
		let mut parameters = Vec::new();
		let mut defaults = Vec::new();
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
					default,
				} => {
					let ty = self.parameter_type(body, type_expression)?;
					let ty = self.formal_type(index, ty);
					// The closure of a default receives all the arguments before it.
					if let Some(default) = default.filter(|_| declaration.default.is_none()) {
						let given = self.local_default(
							(body, outer),
							(written, &defaults),
							function,
							declaration,
							(default, ty),
						)?;
						defaults.push(Some(match given {
							Some(default) => default,
							None => self.optional_input(None, index, offered.unwrap_or(ty))?,
						}));
					}
					(name, ty)
				}
				Parameter::Destructured {
					type_expression, ..
				}
				| Parameter::Anonymous(type_expression) => {
					parameters.push(self.pattern_parameter(body, index, type_expression)?);
					defaults.push(None);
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
			defaults.resize(parameters.len(), None);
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
		defaults.resize(parameters.len(), None);
		Some((parameters, defaults))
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
	outer.access.captures.give(local, declaration.given.clone());
	let followed = declaration.followed.clone();
	let state = &mut outer.locals[local.0 as usize];
	state.local_function = Some(Box::new(declaration));
	state.direct_function = value.is_direct_closure();
	if state.direct_function {
		outer.closures.insert(local, value.clone());
	}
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
	for source in sources {
		outer.borrow_nested(local, source);
	}
	outer.borrow_captures(local, followed.into_iter().map(|source| (source, true)));
	Some(())
}

impl<'tree> Checker<'tree> {
	/// A closure that the compiler writes. Its code names what is around it with
	/// [`Checker::captured`].
	pub(crate) fn written_closure(
		&mut self,
		outer: &mut Body<'tree>,
		(rule, label, parameters): (ReturnRule, &str, &[Type]),
		span: SourceSpan,
		code: crate::components::Written<'_, 'tree>,
	) -> Option<Value> {
		let mut body = Body::new(rule);
		body.receive(parameters, span)?;
		body.access.infer = true;
		let mut block = code(self, &mut body, outer)?;
		let mut result = block.value_type;
		if rule == ReturnRule::Watch {
			self.without_cleanup(&mut body, &mut block, span)?;
			let cleanup = self.add_signature(FunctionType::of_block(Type::Void));
			result = self.optional(cleanup);
		}
		let captures = captures(&body, outer, true, span);
		self.follow_captures(&body, outer);
		let checked = checked_body(body, block.block)?;
		let function = self.generated_function(label, span, parameters.len(), result, checked);
		let ty = self.add_signature(FunctionType {
			names: vec![Name::default(); parameters.len()],
			parameters: parameters.to_vec(),
			..FunctionType::of_block(result)
		});
		let kind = ExpressionKind::Closure(function, captures);
		Some(Value::new(kind, ty, span))
	}
}

/// The environment of a function. What it calls stays borrowed until the function itself is stored.
fn captures(body: &Body, outer: &mut Body, borrowed: bool, span: SourceSpan) -> Vec<Expression> {
	body.locals
		.iter()
		.filter(|local| local.is_read)
		.filter_map(|local| {
			let source = local.capture_from?;
			outer.mark_read(source);
			if !local.direct_function {
				outer.store_function(source);
			} else if !borrowed || local.is_snapshot {
				outer.store_capture(source);
			}
			Some(Value::new(ExpressionKind::Local(source), local.value_type?, span).expression)
		})
		.collect()
}
