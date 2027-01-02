//! Functions and predicates. A call can precede its declaration, and can need the body
//! early for an inferred result or the condition of a predicate.

use std::collections::BTreeSet;

use fa_parser::{Diagnostic, Name, SourceSpan};

use crate::access::Code;
use crate::check::{Checker, checked_body};
use crate::checked::{
	Block, Builtin, Callee, Expression, ExpressionKind, Function, FunctionId, LocalId, Type,
};
use crate::codes;
use crate::components::{Instance, Rendering};
use crate::contracts::Contract;
use crate::facts::{Condition, Side};
use crate::generics::{Definition, MemberInput, Template, Usage};
use crate::identity::identity;
use crate::intervals::Interval;
use crate::members::MethodTarget;
use crate::modules::Reference;
use crate::names::Home;
use crate::portable::Portable;
use crate::scopes::{Body, LocalKind, LocalState, OffsetRule, ReturnRule};
use crate::statements;
use crate::syntax::{self, Parameter, View};
use crate::values::{BlockValue, CallFact, ConditionOf, Effects, Value, Wants};

mod arguments;
mod composition;
mod console;
mod cycles;
mod declarations;
mod effects;
mod environment;
mod factories;
pub(crate) mod foreign;
mod instances;
mod lambdas;
mod local;
mod methods;
mod partial;
mod recursion;
mod values;
mod variadic;

use arguments::CallTarget;
pub(crate) use arguments::DefaultArgument;
pub(crate) use effects::Callbacks;
pub(crate) use lambdas::bind_function;
pub(crate) use local::{LocalDeclaration, LocalFunction, PropertyCode};
pub(crate) use methods::MethodCall;

pub struct FunctionEntry<'tree> {
	pub name: &'tree str,
	pub(crate) identity: u64,
	pub(crate) declaration: Name,
	pub(crate) scope: usize,
	pub(crate) owner: Option<usize>,
	pub is_predicate: bool,
	/// `None` when a part of it is refused: the error is reported, its body is not checked and
	/// its calls report nothing more.
	pub(crate) signature: Option<Signature<'tree>>,
	result: ResultState,
	/// The errors that leave the function, `Never` when it cannot fail.
	errors: ResultState,
	/// Whether the result is given by the body: neither written nor `Void` for a block.
	is_inferred: bool,
	is_checked: bool,
	/// The functions that the body calls, dead code included.
	pub(crate) callees: Vec<usize>,
	/// The checked function, when its body has no error.
	pub checked: Option<Function>,
	/// The file that declares it. A specialized function belongs to those that use it.
	pub(crate) file: Option<usize>,
	/// Whether the body gives a part of what the callers see.
	pub(crate) infers: bool,
	/// The identity of its contract before its body is read, for the next check.
	declared_contract: u64,
	/// What its check warned about.
	pub(crate) warnings: Vec<Diagnostic>,
	/// Whether a rule for its calls depends on the bodies of the whole program.
	pub(crate) needs_program: bool,
	/// See [`Function::asked_at`].
	asked_at: Option<SourceSpan>,
}

impl<'tree> FunctionEntry<'tree> {
	/// Generated bodies occupy the same table as named declarations, so
	/// checking a new specialization never moves an earlier call target.
	fn generated(function: Function) -> Self {
		Self {
			name: "",
			identity: function.identity,
			declaration: Name::default(),
			scope: 0,
			owner: None,
			is_predicate: false,
			signature: None,
			result: ResultState::Known(function.result),
			errors: ResultState::Known(function.body.errors),
			is_inferred: false,
			is_checked: true,
			callees: Vec::new(),
			checked: Some(function),
			file: None,
			infers: false,
			declared_contract: 0,
			warnings: Vec::new(),
			needs_program: false,
			asked_at: None,
		}
	}

	pub(crate) fn is_async(&self) -> bool {
		match (&self.signature, &self.checked) {
			(Some(signature), _) => signature.start.is_async,
			(None, Some(checked)) => checked.body.is_async,
			_ => false,
		}
	}

	/// The result and the errors, once both are known.
	pub(crate) fn outcome(&self) -> Option<(Type, Type)> {
		match (self.result, self.errors) {
			(ResultState::Known(result), ResultState::Known(errors)) => Some((result, errors)),
			_ => None,
		}
	}

	pub fn parameters(&self) -> &[LocalState<'tree>] {
		self.signature.as_ref().map_or(&[], Signature::parameters)
	}

	/// Whether the errors are given by the body: an expression without `throws`.
	fn infers_errors(&self) -> bool {
		self.signature
			.as_ref()
			.is_some_and(|signature| signature.start.declared_errors.is_none())
	}

	/// Changes what the body gives, not what the declaration writes.
	fn infer(&mut self, result: ResultState, errors: ResultState) {
		if self.is_inferred {
			self.result = result;
		}
		if self.infers_errors() {
			self.errors = errors;
		}
	}

	/// Whether it only calls the function that its declaration computes.
	pub(crate) fn forwards(&self) -> bool {
		(self.signature.as_ref()).is_some_and(|signature| signature.forward.is_some())
	}

	/// The body, when its text tells nothing more to the callers than what they infer from it.
	pub(crate) fn hidden_body(&self) -> Option<usize> {
		let signature = self.signature.as_ref()?;
		(!self.is_predicate && !self.forwards()).then_some(signature.body)
	}

	/// A call met while the errors were inferred read none: right only if there are none.
	pub(crate) fn infers_failures(&self) -> bool {
		self.infers_errors()
			&& matches!(self.errors, ResultState::Known(errors) if errors != Type::Never)
	}
}

/// What the body of a function tells its callers, for the next check.
#[derive(Debug)]
pub(crate) struct Told {
	result: Portable,
	errors: Portable,
	condition: Option<Condition>,
	lent: Vec<bool>,
	gives_fresh: bool,
}

pub(crate) struct Signature<'tree> {
	variadic: bool,
	parameter_nodes: &'tree [usize],
	/// A declaration forwarding calls to a statically known function value.
	forward: Option<Box<declarations::Forward>>,
	/// What gives the function, when no code of the program does.
	outside: Option<Box<foreign::Given>>,
	start: Body<'tree>,
	defaults: Vec<Option<DefaultArgument>>,
	pub(crate) contract: Contract,
	/// The condition of a predicate, once its body has been checked.
	condition: Option<Condition>,
	/// The type written after `throws`.
	errors: Option<usize>,
	body: usize,
}

impl<'tree> Signature<'tree> {
	/// A predicate in a clause can also bind temporaries after the parameters.
	fn parameters(&self) -> &[LocalState<'tree>] {
		&self.start.locals[..self.defaults.len()]
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResultState {
	Known(Type),
	/// The signature can be needed early, when a field default calls the function.
	Unread(usize),
	/// Reading the signature or inferring the result from the body.
	Pending,
	/// The result can't be known: the error is already reported.
	Failed,
}

impl<'tree> Checker<'tree> {
	/// Reserve function numbers in file order. Read predicate signatures first for clauses.
	/// A default can need another signature while resolving the types.
	pub fn declare_functions(&mut self, statements: &[usize]) {
		for &statement in statements {
			match syntax::view(self.tree, statement) {
				View::Function { name, is_predicate } => {
					self.declare_function(name, is_predicate, statement, None);
				}
				View::TypeDeclaration {
					name,
					parameters,
					value,
				} => {
					let component = self.declared_types.len();
					self.declare_type(name, parameters, value);
					let is_declared = component < self.declared_types.len();
					if is_declared && syntax::component(self.tree, value).is_some() {
						self.instance_function(Instance {
							component,
							rendering: Rendering::Checked,
						});
					}
				}
				View::Destructuring { pattern, .. } => {
					self.top_level_values
						.extend(syntax::binding_names(self.tree, pattern));
				}
				View::Declaration { name, .. } | View::Use { name, .. } => {
					self.top_level_values.push(name);
				}
				_ => {}
			}
		}
	}

	/// Check one scope once. Resolving a declaration can add other declarations.
	pub fn check_declarations(&mut self, first_type: usize, first_function: usize) {
		let functions = first_function..self.functions.len();
		let types = first_type..self.declared_types.len();
		for function in functions.clone() {
			if self.functions[function].is_predicate {
				self.read_function(function);
			}
		}
		for position in types {
			let span = self.declared_types[position].name.span();
			self.resolved(position, span);
		}
		for function in functions {
			self.read_function(function);
		}
	}

	pub(crate) fn check_bodies(&mut self, first_function: usize) {
		for function in first_function..self.functions.len() {
			self.check_function(function);
		}
	}

	/// A generic application in a global, test or function can add declarations. The bodies of
	/// a file that nothing changed wait for a caller that needs them.
	fn finish_from(&mut self, mut next: usize) {
		while next < self.functions.len() {
			self.read_function(next);
			if !self.is_known(next) {
				self.check_function(next);
			}
			next += 1;
		}
	}

	pub fn finish_functions(&mut self) -> usize {
		self.finish_from(0);
		self.follow_changes();
		let executable = self.functions.len();
		self.check_member_ownership();
		self.finish_from(executable);
		self.build_graph();
		self.recall();
		self.find_cycles();
		self.report_recursion();
		self.check_actions();
		executable
	}

	fn report_recursion(&mut self) {
		for function in 0..self.functions.len() {
			let entry = &self.functions[function];
			let infers =
				entry.is_inferred || entry.is_predicate || self.graph[function].infers_failures;
			if !infers || !self.share_cycle(function, function) {
				continue;
			}
			let name = entry.name;
			let (code, advice) = if entry.is_predicate {
				(
					codes::RECURSIVE_PREDICATE,
					"other predicates: a predicate names one condition, which cannot contain itself",
				)
			} else if entry.is_inferred {
				(
					codes::RECURSION_WITHOUT_TYPE,
					"other functions: write its result type, like `(…): Integer =>`",
				)
			} else {
				(
					codes::RECURSION_WITHOUT_TYPE,
					"other functions, and can fail: write its errors, like `(…): Integer throws Failure =>`",
				)
			};
			let message = format!("`{name}` calls itself, directly or through {advice}");
			self.error(code, message, entry.declaration.span());
		}
	}

	fn declare_function(
		&mut self,
		name: Name,
		is_predicate: bool,
		statement: usize,
		owner: Option<usize>,
	) {
		let text = self.text(name);
		if self.is_declared(owner, text) {
			self.error(
				codes::DECLARED_TWICE,
				format!("`{text}` is already declared: give this function another name"),
				name.span(),
			);
		}
		let parameters = syntax::function_generics(self.tree, statement);
		// A member of Box<T> depends on T even if it has no parameters
		// of its own. Reserve its body when the concrete member is used.
		let specialized = owner
			.and_then(|owner| self.specialized_owner(owner))
			.is_some();
		if specialized
			|| ((!parameters.is_empty() || self.has_generic_callbacks(statement))
				&& syntax::function_expression(self.tree, statement).is_none())
		{
			self.register_generic(
				name,
				owner,
				parameters,
				Definition::Function {
					statement,
					is_predicate,
				},
			);
			return;
		}
		if !is_predicate {
			if owner.is_none() && self.defer_adapter(name, statement) {
				return;
			}
			self.register_returned_parameter(name, statement, owner);
		}
		self.reserve_function(name, is_predicate, statement, owner, 0);
	}

	pub(crate) fn reserve_function(
		&mut self,
		name: Name,
		is_predicate: bool,
		statement: usize,
		owner: Option<usize>,
		arguments: u64,
	) {
		let text = self.text(name);
		let identity = self.member_identity(name, owner, arguments);
		let specialized =
			arguments != 0 || owner.is_some_and(|owner| self.specialized_owner(owner).is_some());
		let file = self.modules.declaring_file().filter(|_| !specialized);
		let home = Home::new(owner, self.modules.current);
		self.names.add_function(home, text, self.functions.len());
		let is_library = self.modules.is_library(self.modules.file());
		self.functions.push(FunctionEntry {
			name: text,
			identity,
			declaration: name,
			scope: self.modules.current,
			owner,
			is_predicate,
			signature: None,
			result: ResultState::Unread(statement),
			errors: ResultState::Pending,
			is_inferred: false,
			is_checked: false,
			callees: Vec::new(),
			checked: None,
			file,
			infers: true,
			declared_contract: 0,
			warnings: Vec::new(),
			needs_program: false,
			asked_at: self.generics.asked_at.filter(|_| is_library),
		});
	}

	pub(crate) fn read_function(&mut self, function: usize) {
		let ResultState::Unread(statement) = self.functions[function].result else {
			return;
		};
		self.functions[function].result = ResultState::Pending;
		self.in_function(function, |checker| {
			checker.once(None, |checker| checker.read_signature(function, statement))
		});
	}

	fn read_signature(&mut self, function: usize, statement: usize) {
		let entry = &self.functions[function];
		let span = entry.declaration.span();
		let is_predicate = entry.is_predicate;
		let valid = entry.owner.is_some() && entry.name.starts_with('#')
			|| self.valid_name(entry.declaration);
		if let Some((signature, result)) = self.nested(span, 1, |checker| {
			checker.signature(function, statement, is_predicate)
		}) && valid
		{
			let is_recorded = self.revision.is_recorded();
			let contract = is_recorded.then(|| self.contract_identity(&signature.contract));
			let entry = &mut self.functions[function];
			entry.declared_contract = contract.unwrap_or_default();
			entry.errors = signature
				.start
				.declared_errors
				.map_or(ResultState::Pending, ResultState::Known);
			entry.infers = is_predicate
				|| signature.start.access.infers_changes()
				|| [entry.errors, result].contains(&ResultState::Pending);
			entry.signature = Some(signature);
			entry.result = result;
			entry.is_inferred = result == ResultState::Pending;
		} else {
			self.functions[function].result = ResultState::Failed;
		}
	}

	pub(crate) fn arrow_signature(&mut self, index: usize) -> Option<syntax::Signature<'tree>> {
		let signature = syntax::specialized_signature(self.tree, index);
		if signature.is_none() {
			self.error(
				codes::TYPE_MISMATCH,
				"Write the function signature with parameters followed by `=>`",
				self.span(index),
			);
		}
		signature
	}

	/// The signature of the function declared at `index` and its result, or `None` after
	/// reporting what it refuses.
	fn signature(
		&mut self,
		function: usize,
		index: usize,
		is_predicate: bool,
	) -> Option<(Signature<'tree>, ResultState)> {
		if let Some(&instance) = self.components.instances.get(&function) {
			return self.instance_signature(instance, index);
		}
		if let Some((annotation, expression)) = syntax::function_expression(self.tree, index) {
			return self.expression_signature(annotation, expression, self.adapted_first(function));
		}
		let signature = self.arrow_signature(index)?;
		let variadic = self.check_variadic(signature.parameters)?;
		let mut start = Body::new(ReturnRule::NotWritten);
		start.is_async = signature.is_async;
		let is_block = matches!(syntax::view(self.tree, signature.body), View::Block(_));
		start.declared_errors = match signature.errors {
			Some(written) => Some(self.declared_errors(written)?),
			None if is_block => Some(Type::Never),
			None => None,
		};
		let mut defaults = Vec::new();
		let mut entry = None;
		let mut is_refused = false;
		for position in 0..signature.parameters.len() {
			let owner = self.functions[function].owner.filter(|_| position == 0);
			let default = self.parameter(
				function,
				owner,
				signature.parameters,
				&defaults,
				&mut start,
				&mut entry,
			);
			is_refused |= default.is_none();
			defaults.push(default.flatten());
		}
		start.access.parameters = defaults.len();
		if variadic {
			start.access.variadic = Some(LocalId((signature.parameters.len() - 1) as u32));
		}
		if !is_refused {
			self.dependent_parameters(&mut start, signature.parameters)?;
			self.check_action(function, &start, &signature.requirements)?;
			self.declare_requirements(&mut start, &signature.requirements)?;
		}
		let result_type = match signature.result_type {
			Some(written) => {
				let result = self.return_type(&mut start, written)?;
				Some(self.success_type(result, self.span(written))?)
			}
			None if is_predicate => Some(Type::Boolean),
			None => None,
		};
		self.receive_handlers(&mut start, &defaults, result_type);
		let result = match result_type {
			Some(result) => {
				start.return_rule = ReturnRule::Written(result);
				ResultState::Known(result)
			}
			None if is_block => ResultState::Known(Type::Void),
			None => ResultState::Pending,
		};
		if is_refused {
			return None;
		}
		let inferred = !is_predicate && !is_block && signature.postconditions.is_empty();
		self.declare_taken(&mut start, signature.parameters, None);
		self.declare_access(
			&mut start,
			defaults.len(),
			&signature.mutations,
			&signature.invalidations,
			inferred,
		)?;
		let declaration = self.functions[function].declaration;
		start.access.infer_unwritten = !inferred && self.changes_unwritten(declaration);
		let contract = self.signature_contract(
			&mut start,
			result,
			signature.preconditions,
			signature.postconditions,
		)?;
		Some((
			Signature {
				variadic,
				parameter_nodes: signature.parameters,
				forward: None,
				outside: None,
				start,
				defaults,
				contract,
				condition: None,
				errors: signature.errors,
				body: signature.body,
			},
			result,
		))
	}

	fn signature_contract(
		&mut self,
		start: &mut Body<'tree>,
		result: ResultState,
		preconditions: Vec<(SourceSpan, usize)>,
		postconditions: Vec<(SourceSpan, usize)>,
	) -> Option<Contract> {
		let parameters = start.access.parameters;
		let clause_span = preconditions
			.first()
			.or(postconditions.first())
			.map(|&(span, _)| span);
		let result_range = match result {
			ResultState::Known(result) if !postconditions.is_empty() => Interval::of_type(result),
			_ => None,
		};
		let result_value = result_range.map(|range| start.facts.new_value(range));
		let preconditions = self.clauses(start, preconditions, ConditionOf::Where)?;
		let mut contract = Contract {
			access: Box::new(start.access.interface.clone()),
			preconditions,
			..Contract::default()
		};
		let published = match postconditions.first() {
			Some(&(span, _)) => {
				let mut reading = start.clone();
				reading.access.observations.ensures = true;
				self.declare_result(&mut reading, result, result_value, span)?;
				contract.guarantees =
					self.clauses(&mut reading, postconditions, ConditionOf::Ensures)?;
				// a parameter read only by a guarantee is used
				for (parameter, read) in start.locals.iter_mut().zip(&reading.locals) {
					parameter.is_read |= read.is_read;
				}
				contract.publish(&reading, parameters, result_value, None)
			}
			None => clause_span.is_none() || contract.publish(start, parameters, None, None),
		};
		if !published {
			self.error(
				codes::INVALID_CLAUSE,
				"A clause must refer only to stable parameter observations and the result",
				clause_span?,
			);
			return None;
		}
		contract.record_entry(start)?;
		Some(contract)
	}

	/// Declares `result` after the parameters, for the guarantees of a function that returns a
	/// value of a written type: it names `value`, the one a call gives after its arguments. A
	/// parameter can't take its name.
	fn declare_result(
		&mut self,
		body: &mut Body<'tree>,
		result: ResultState,
		value: Option<Side>,
		span: SourceSpan,
	) -> Option<()> {
		let clash = match result {
			ResultState::Known(result) if result.has_values() => {
				match body.declare("result", span, LocalKind::Parameter, Some(result)) {
					Ok(local) => {
						if let Some(value) = value {
							body.facts.assign(local, value);
						}
						None
					}
					Err(clash) => Some(clash),
				}
			}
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
	pub fn guarantees(&self) -> Option<(&'tree str, usize, &Contract)> {
		let entry = self.functions.get(self.caller?)?;
		let signature = entry.signature.as_ref()?;
		Some((
			entry.name,
			signature.parameters().len(),
			&signature.contract,
		))
	}

	/// Function definitions require a receiver to be written as bare
	/// `self`. A signature inside a structural constraint has its own rules.
	fn definition_parameter(&mut self, index: usize, receiver: bool) -> Option<Parameter> {
		let parameter = syntax::parameter(self.tree, index);
		match parameter {
			Parameter::Typed { name, .. } | Parameter::Untyped(name)
				if self.text(name) == "self" =>
			{
				if !receiver {
					self.error(
						codes::MISPLACED_SELF,
						"Write `self` only as the first parameter of a method",
						name.span(),
					);
				} else if matches!(parameter, Parameter::Typed { .. }) {
					self.error(
						codes::TYPED_SELF,
						"Remove this type annotation. The enclosing type gives `self` its type",
						name.span(),
					);
				} else if syntax::identifier(self.tree, index).is_none() {
					self.error(
						codes::MISPLACED_SELF,
						"Write `self` without a spread or a default",
						self.span(index),
					);
				} else {
					return Some(parameter);
				}
				None
			}
			Parameter::Destructured { .. } | Parameter::Anonymous(_)
				if syntax::variadic(self.tree, index) =>
			{
				self.error(
					codes::VARIADIC_POSITION,
					"Give the variadic parameter a name and destructure it in the body",
					self.span(index),
				);
				None
			}
			_ => Some(parameter),
		}
	}

	fn untyped_pattern(&mut self, index: usize) {
		self.error(
			codes::UNTYPED_PARAMETER,
			"Write a type after the pattern or give each field its type",
			self.span(index),
		);
	}

	/// Check the default before putting this parameter in scope.
	fn parameter(
		&mut self,
		function: usize,
		owner: Option<usize>,
		parameters: &'tree [usize],
		defaults: &[Option<DefaultArgument>],
		body: &mut Body<'tree>,
		entry: &mut Option<FunctionId>,
	) -> Option<Option<DefaultArgument>> {
		let position = defaults.len();
		let index = parameters[position];
		let (name, type_expression, default) = match self
			.definition_parameter(index, owner.is_some())?
		{
			Parameter::Destructured {
				type_expression, ..
			}
			| Parameter::Anonymous(type_expression) => {
				self.pattern_parameter(body, index, type_expression)?;
				return Some(None);
			}
			Parameter::Typed {
				name,
				type_expression,
				default,
			} => (name, Some(type_expression), default),
			Parameter::Untyped(name) if self.text(name) != "self" => {
				if !self.valid_name(name) {
					return None;
				}
				let text = self.text(name);
				self.error(
					codes::UNTYPED_PARAMETER,
					format!("The parameter `{text}` has no type: write it, like `{text}: Integer`"),
					name.span(),
				);
				return None;
			}
			Parameter::Untyped(name) => (name, None, None),
			Parameter::MissingType => {
				self.untyped_pattern(index);
				return None;
			}
			Parameter::Invalid => return None,
		};
		let text = self.text(name);
		if text == "self" {
			let ty = match self.resolved(owner?, name.span())? {
				// The function runs inside the worker, whose contents it uses directly.
				worker @ Type::Cell(contents) if self.types.is_worker(worker) => {
					Type::Object(contents)
				}
				ty => ty,
			};
			let receiver = body
				.declare(text, name.span(), LocalKind::Parameter, Some(ty))
				.ok()?;
			body.mark_read(receiver);
			return Some(None);
		}
		let value_type = self
			.callback_parameter(name)
			.or_else(|| self.returned_binding(name))
			.or_else(|| type_expression.and_then(|written| self.parameter_type(body, written)));
		// An entry point receives the same `arguments` as its file.
		if text != "arguments"
			|| self.modules.exported() != Some(self.functions[function].declaration)
		{
			self.check_binding(name);
		}
		if !self.valid_name(name) {
			return None;
		}
		let value_type = self.formal_type(index, value_type?);
		let default = match default {
			Some(expression) => {
				let before = (parameters, defaults);
				match self.caller_default(Some(function), body, before, expression, value_type)? {
					Some(default) => Some(default),
					None => Some(self.entry_default(entry, body.is_async, index, value_type)?),
				}
			}
			None => None,
		};
		let Ok(local) = body.declare(text, name.span(), LocalKind::Parameter, Some(value_type))
		else {
			self.error(
				codes::DECLARED_TWICE,
				format!("`{text}` is already a parameter: give this one another name"),
				name.span(),
			);
			return None;
		};
		body.locals[local.0 as usize].direct_function = self.types.is_callback(value_type);
		Some(default)
	}

	pub fn function_named(&self, name: &str) -> Option<FunctionId> {
		let declaration = self.modules.lookup(name)?;
		let scope = self.modules.scope_of(declaration);
		let function = self
			.names
			.function(Home::Scope(scope), self.text(declaration))?;
		(self.functions[function].declaration == declaration).then_some(FunctionId(function as u32))
	}

	/// Checks the body of a function once: in the order of the file, or earlier, when a call
	/// needs its inferred result or its condition. An earlier check can already tell them.
	pub(crate) fn check_function(&mut self, function: usize) {
		let entry = &self.functions[function];
		if !entry.is_checked && !(self.is_known(function) && self.hear(function).is_some()) {
			self.read_body(function);
		}
	}

	/// Checks a body whose code is needed.
	fn read_body(&mut self, function: usize) {
		let entry = &mut self.functions[function];
		let is_heard = entry
			.checked
			.as_ref()
			.is_some_and(|checked| checked.is_reused);
		if std::mem::replace(&mut entry.is_checked, true) && !is_heard {
			return;
		}
		entry.infer(ResultState::Pending, ResultState::Pending);
		let entry = &self.functions[function];
		let asked_at = std::mem::replace(&mut self.generics.asked_at, entry.asked_at);
		let holder = self.holder.replace(function);
		self.in_function(function, |checker| {
			checker.once(Some(function), |checker| {
				checker.check_recursive(function);
			});
		});
		self.holder = holder;
		self.generics.asked_at = asked_at;
	}

	/// What the callers need to know from the body, if it has a portable form.
	pub(crate) fn told(&self, function: usize) -> Option<Told> {
		let entry = &self.functions[function];
		let contract = &entry.signature.as_ref()?.contract;
		let checked = entry.checked.as_ref()?;
		if self.contract_identity(contract) != entry.declared_contract {
			return None;
		}
		Some(Told {
			result: self.portable(checked.result)?,
			errors: self.portable(checked.body.errors)?,
			condition: entry.signature.as_ref()?.condition.clone(),
			lent: checked.lent(),
			gives_fresh: checked.body.gives_fresh,
		})
	}

	/// Takes from the earlier check what the callers need to know from the body.
	fn hear(&mut self, function: usize) -> Option<()> {
		let outline = self.revision.outline(self.functions[function].identity)?;
		let told = outline.told.as_ref()?;
		let result = self.install(&told.result)?;
		let errors = self.install(&told.errors)?;
		self.recall_function(function)?;
		let entry = &mut self.functions[function];
		entry.is_checked = true;
		entry.infer(ResultState::Known(result), ResultState::Known(errors));
		entry
			.signature
			.as_mut()?
			.condition
			.clone_from(&told.condition);
		let checked = entry.checked.as_mut()?;
		checked.result = result;
		checked.body.errors = errors;
		checked.body.gives_fresh = told.gives_fresh;
		let inputs: Vec<_> = checked.body.inputs(checked.parameter_count).collect();
		for (input, lent) in inputs.into_iter().zip(&told.lent) {
			checked.body.locals[input.0 as usize].direct_function = *lent;
		}
		Some(())
	}

	/// What the body of a function tells its callers.
	pub(crate) fn inferences(&self, entry: &FunctionEntry) -> u64 {
		let ty = |state| match state {
			ResultState::Known(ty) => Some(self.types.identity(ty)),
			_ => None,
		};
		let contract = entry.signature.as_ref();
		let contract = contract.map(|signature| self.contract_identity(&signature.contract));
		let body = entry.checked.as_ref().map(|function| {
			// The order of the code around a call depends on what it changes.
			let written = function.body.written_modules();
			let written = written.map(|id| self.globals.module(id).identity);
			let written = written.collect::<BTreeSet<_>>();
			(function.lent(), written, function.body.gives_fresh)
		});
		identity((ty(entry.result), ty(entry.errors), contract, body))
	}

	/// Gives a function that an earlier check read what its callers need of it.
	pub(crate) fn recall_function(&mut self, function: usize) -> Option<()> {
		let entry = &self.functions[function];
		let signature = entry.signature.as_ref()?;
		let defaults = signature.defaults.clone();
		let known = |state| match state {
			ResultState::Known(ty) => ty,
			_ => Type::Never,
		};
		let mut recalled = Function {
			name: String::new(),
			identity: entry.identity,
			is_reused: true,
			span: entry.declaration.span(),
			parameter_count: defaults.len(),
			result: known(entry.result),
			body: checked_body(signature.start.clone(), Block::default())?,
			outside: None,
			asked_at: None,
		};
		recalled.body.errors = known(entry.errors);
		let recalled = self.with_entry_defaults(recalled, &defaults);
		self.functions[function].checked = Some(recalled);
		if let Some(target) = defaults.iter().find_map(DefaultArgument::implementation) {
			let implementation = &mut self.functions[target.0 as usize].checked;
			implementation.as_mut()?.is_reused = true;
		}
		Some(())
	}

	/// The outcome of a rule for the body being checked depends on other bodies.
	pub(crate) fn needs_program(&mut self) {
		if let Some(holder) = self.holder {
			self.functions[holder].needs_program = true;
		}
	}

	fn check_body(&mut self, function: usize) {
		let entry = &self.functions[function];
		let Some(signature) = &entry.signature else {
			return;
		};
		let (name, result, body_index) = (entry.name, entry.result, signature.body);
		let span = entry.declaration.span();
		if let Some(forward) = &signature.forward {
			let checked = self.forwarder(
				function,
				forward.ty,
				forward.value.clone(),
				body_index,
				span,
			);
			self.functions[function].checked = checked;
			return;
		}
		if signature.outside.is_some() {
			self.functions[function].checked = self.declared_outside(function);
			return;
		}
		let written_errors = signature.errors;
		let mut body = signature.start.clone();
		let parameter_count = signature.parameters().len();
		let is_predicate = entry.is_predicate;
		if !is_predicate {
			for parameter in body.locals.iter_mut().take(parameter_count) {
				if matches!(
					parameter.value_type,
					Some(Type::Array(_) | Type::Table(_) | Type::Object(_) | Type::Union(_))
				) {
					parameter.kind = LocalKind::Mutable;
				}
			}
		}
		let wants = match result {
			ResultState::Known(Type::Void) => Wants::Discard,
			ResultState::Known(result) if result.has_values() => Wants::Result(result),
			_ => Wants::Any,
		};
		let parameters = signature.parameter_nodes;
		let defaults = signature.defaults.clone();
		let block = self
			.parameter_bindings(&mut body, parameters, &defaults)
			.and_then(|bindings| {
				let instance = self.components.instances.get(&function).copied();
				let mut block = if let Some(instance) = instance {
					self.instance_body(&mut body, instance)
				} else if is_predicate {
					self.predicate_body(function, &mut body, body_index)
				} else {
					statements::function_body(self, &mut body, body_index, wants)
				}?;
				block.block.statements.splice(..0, bindings);
				Some(block)
			});
		let result = self.body_result(&body, body_index, result, wants, block.as_ref());
		if result.is_some() {
			self.report_unused(&body);
		}
		let errors = match block {
			Some(_) => self.exact_errors(name, &body, written_errors),
			// The callers of a function with an error in its body are still checked.
			None => (!self.misses_errors(body_index)).then_some(body.errors),
		};
		if block.is_some() {
			self.finish_access(function, &body);
		}
		let checked = block.zip(result).and_then(|(block, result)| {
			DefaultArgument::store_callbacks(&defaults, &mut body);
			let gives_fresh = self.gives_fresh(&body, &block.block);
			let mut body = checked_body(body, block.block)?;
			body.gives_fresh = gives_fresh;
			let function = Function {
				span,
				name: self.function_label(function),
				identity: self.functions[function].identity,
				is_reused: false,
				parameter_count,
				result,
				body,
				outside: None,
				asked_at: self.functions[function].asked_at,
			};
			Some(self.with_entry_defaults(function, &defaults))
		});
		let declaration = &self.functions[function];
		// Nothing shows where a destructor runs, so it changes nothing that the code around it
		// knows.
		if name == "destroy"
			&& declaration.owner.is_some()
			&& checked.as_ref().is_some_and(|function| {
				let signature = declaration.signature.as_ref();
				function.result != Type::Void
					|| function.body.errors != Type::Never
					|| signature.is_some_and(|s| !s.contract.access.changes_nothing())
			}) {
			self.bad_destructor(span);
		}
		if let Some(entry) = self.functions.get_mut(function) {
			entry.checked = checked;
			if entry.result == ResultState::Pending {
				entry.result = result.map_or(ResultState::Failed, ResultState::Known);
			}
			if entry.errors == ResultState::Pending {
				entry.errors = errors.map_or(ResultState::Failed, ResultState::Known);
			}
		}
	}

	/// Whether a body with an error can let out some that the check did not see: it has a `try` or
	/// a `throw`, or it forgot one.
	fn misses_errors(&self, index: usize) -> bool {
		let code = syntax::span(self.tree, index);
		syntax::may_throw(self.tree, index)
			|| self.diagnostics.iter().any(|known| {
				known.code == Some(codes::UNHANDLED_ERROR)
					&& (code.start..code.end).contains(&known.span.start)
			})
	}

	fn body_result(
		&mut self,
		body: &Body<'tree>,
		body_index: usize,
		result: ResultState,
		wants: Wants,
		block: Option<&BlockValue>,
	) -> Option<Type> {
		// an end without a value returns too
		if !matches!(wants, Wants::Result(_)) {
			self.prove_guarantees(body, None, self.end_of(body_index));
		}
		let never_returns = block
			.as_ref()
			.is_some_and(|block| !block.effects.completes && body.bare_return.is_none());
		match (block, result) {
			(_, ResultState::Unread(_) | ResultState::Failed) | (None, _) => None,
			(Some(_), ResultState::Known(Type::Never) | ResultState::Pending) if never_returns => {
				Some(Type::Never)
			}
			(Some(_), ResultState::Known(Type::Never)) => {
				self.error(
					codes::NEVER_COMPLETES,
					"The end of this function can be reached, but its type is `Never`: a function of type `Never` always stops the program or loops forever",
					self.end_of(body_index),
				);
				None
			}
			(Some(block), ResultState::Known(expected)) => {
				let is_missing = expected != Type::Void
					&& block.effects.completes
					&& block.value_type == Type::Void;
				if is_missing {
					self.missing_result(expected, body_index);
				}
				(!is_missing).then_some(expected)
			}
			(Some(block), ResultState::Pending) => self
				.inferred(body, block.value_type)
				.and_then(|result| self.inferred_type(result, self.span(body_index)))
				.and_then(|result| self.success_type(result, self.span(body_index))),
		}
	}

	/// The last character of the body at `index`: its closing brace.
	pub(super) fn end_of(&self, index: usize) -> SourceSpan {
		let end = self.span(index).end;
		SourceSpan::new(end.saturating_sub(1), end)
	}

	fn predicate_body(
		&mut self,
		function: usize,
		body: &mut Body<'tree>,
		index: usize,
	) -> Option<BlockValue> {
		self.validate_condition(body, index)?;
		body.offsets = OffsetRule::MustFit;
		let value = self.boolean(body, index)?;
		let signature = self.functions[function].signature.as_mut()?;
		let mut condition = value.condition();
		if !signature
			.contract
			.publish(body, signature.defaults.len(), None, Some(&mut condition))
		{
			self.error(
				codes::INVALID_CLAUSE,
				"A predicate must refer only to stable parameter observations",
				self.span(index),
			);
			return None;
		}
		signature.condition = Some(condition);
		Some(value.into_block())
	}

	fn missing_result(&mut self, expected: Type, body_index: usize) {
		self.error(
			codes::MISSING_RESULT,
			format!(
				"This function gives {}, but its end gives none: end it with a value or a `return`",
				self.describe(expected)
			),
			self.end_of(body_index),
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

	/// A call can change mutable properties: their places then receive the new values.
	pub fn call(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		callee: usize,
		arguments: &'tree [usize],
		wants: Wants,
	) -> Option<Value> {
		let known = body.changed_properties.len();
		let value = self.called_value(body, index, callee, arguments, wants);
		if self.components.display.is_none() && body.changed_properties.len() == known {
			return value;
		}
		self.after_call(body, value?, known)
	}

	/// The value of a call, with the keys of its elements, then the new values of the properties that
	/// it changed. It is apart from `call`, which calls that nest repeat on the stack.
	fn after_call(&mut self, body: &mut Body<'tree>, value: Value, known: usize) -> Option<Value> {
		let value = if self.components.display.is_some() {
			self.replaced_end(body, value.span())?;
			self.placed_elements(body, value)?
		} else {
			value
		};
		if body.changed_properties.len() == known {
			return Some(value);
		}
		let span = value.span();
		if value.value_type() == Type::Void {
			let mut block = value.into_block();
			block
				.block
				.statements
				.extend(self.set_changed(body, known, span)?);
			return Some(block.into_value(span));
		}
		self.held(body, value, span, |checker, body, local| {
			let statements = checker.set_changed(body, known, span)?;
			let mut block = checker.local_value(body, local, span)?.into_block();
			block.block.statements.splice(0..0, statements);
			Some(block.into_value(span))
		})
	}

	/// A call: of a function of the file, or of a built-in.
	fn called_value(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		callee: usize,
		arguments: &'tree [usize],
		wants: Wants,
	) -> Option<Value> {
		let span = self.span(index);
		if let View::Name(name) = syntax::view(self.tree, callee)
			&& let name = self.text(name)
		{
			if syntax::RENDERERS.contains(&name) {
				return self.renderer_call(body, name, arguments, span);
			}
			if syntax::TICKETS.contains(&name) {
				return self.ticket_call(body, name, arguments, span);
			}
		}
		if self.callback_at(body, callee).is_some() {
			return self.call_callback_instance(body, callee, arguments, wants, span);
		}
		if let Some(id) =
			self.inferred_member(body, callee, MemberInput::Arguments(arguments), wants)?
		{
			return self.conversion(body, Type::Tagged(id), arguments, span);
		}
		if let Some((template, explicit)) = self.generic_at(Some(body), callee) {
			let explicit = explicit.unwrap_or_default();
			return self.generic_call(body, template, explicit, arguments, span, wants);
		}
		if let Some((target, _)) = syntax::application(self.tree, callee)
			&& self.referenced_function(body, target).is_some()
		{
			self.error(
				codes::GENERIC_ARITY,
				"This function takes no generic arguments",
				self.span(callee),
			);
			return None;
		}
		if let View::Name(name) = syntax::view(self.tree, callee)
			&& let name @ ("pick" | "omit") = self.text(name)
			&& body.lookup(name).is_none()
			&& self.function_named(name).is_none()
		{
			return self.select_fields(body, name, arguments, span);
		}
		if let Some(constructor) = self.collection_constructor(body, callee) {
			return self.construct_collection(body, constructor, arguments, span, wants);
		}
		let qualified_member = if let View::Access(operands) = syntax::view(self.tree, callee) {
			match self.qualified(Some(body), operands)? {
				Some((Reference::Function(function), len)) if len == operands.len() => {
					return self.user_call(body, function, None, arguments, span);
				}
				Some((Reference::Sleep, len)) if len == operands.len() => {
					let sleep = self.sleep(self.span(callee))?;
					return self.indirect_call(body, sleep, arguments, span);
				}
				Some((Reference::Value(declaration), len)) if len == operands.len() => {
					let local = self.module_local(body, declaration)?;
					return self.value_call(body, local, callee, arguments, span);
				}
				Some((Reference::Type(position), len)) if len == operands.len() => {
					let name = self.text(self.declared_types[position].name);
					return match self.resolved(position, span)? {
						Type::Object(object) => self.constructor_call(name, object, span),
						destination => self.conversion(body, destination, arguments, span),
					};
				}
				Some((Reference::Type(position), len)) if operands.len() == len + 1 => {
					Some((self.resolved(position, span)?, &operands[len]))
				}
				None if operands.len() == 2 => self
					.type_qualifier(body, operands[0])
					.map(|ty| (ty, &operands[1])),
				_ => None,
			}
		} else {
			None
		};
		if let Some((qualifier, second)) = qualified_member {
			return self.qualified_call(body, qualifier, *second, callee, arguments, span);
		}
		if let Some(name) = self.called_type(body, callee) {
			return match self.constructor_type(callee)? {
				Type::Object(object) => self.constructor_call(name, object, span),
				destination => self.conversion(body, destination, arguments, span),
			};
		}
		let (target, explicit) = syntax::application(self.tree, callee).unwrap_or((callee, &[]));
		if let Some(operands) = self.method(body, target) {
			return self.method_call(
				body,
				MethodTarget::Path(operands),
				explicit,
				arguments,
				wants,
				span,
			);
		}
		let indirect = match syntax::view(self.tree, callee) {
			View::Name(name) => {
				if let Some(local) = body.lookup(self.text(name)) {
					if body.local(local)?.local_function.is_some() {
						return self.nested(span, 1, |checker| {
							checker.local_call(body, local, arguments, span)
						});
					}
					return self.value_call(body, local, callee, arguments, span);
				}
				let text = self.text(name);
				self.global_named(body, text).is_some() || self.modules.names_sleep(text)
			}
			View::Access(_) => false,
			_ => true,
		};
		if indirect {
			let function = self.value(body, callee, Wants::Operand)?;
			return self.indirect_call(body, function, arguments, span);
		}
		let callee = self.callee(body, callee);
		self.direct_call(body, callee, None, arguments, span)
	}

	/// A call of a generic function, or of a generic type.
	fn generic_call(
		&mut self,
		body: &mut Body<'tree>,
		template: Template<'tree>,
		explicit: &'tree [usize],
		arguments: &'tree [usize],
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		if template.is_function() {
			let usage = Usage::Call(body, arguments, 0, wants);
			let function = self.applied_function(template, explicit, span, usage)?;
			return self.user_call(body, function, None, arguments, span);
		}
		let ty = self.reflecting(Some(body), explicit, |checker| {
			checker.applied_type(template, explicit, span)
		})?;
		match ty {
			Type::Object(object) => self.constructor_call(self.text(template.name), object, span),
			destination => self.conversion(body, destination, arguments, span),
		}
	}

	/// A call of the function that a local holds.
	fn value_call(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		callee: usize,
		arguments: &'tree [usize],
		span: SourceSpan,
	) -> Option<Value> {
		let function = self.local_value(body, local, self.span(callee))?;
		self.indirect_call(body, function, arguments, span)
	}

	/// A call of a member of a type, like `Color.parse(text)`.
	fn qualified_call(
		&mut self,
		body: &mut Body<'tree>,
		qualifier: Type,
		member: usize,
		callee: usize,
		arguments: &'tree [usize],
		span: SourceSpan,
	) -> Option<Value> {
		if let View::Name(name) = syntax::view(self.tree, member) {
			let text = self.text(name);
			if let Some(method) = self.method_id(qualifier, text) {
				return self.user_call(body, method, None, arguments, span);
			}
			if let Type::Enumeration(id) = qualifier {
				if text == "parse" {
					return self.parse_text(body, qualifier, arguments, span);
				}
				self.enumeration_property(id, name, span)?;
				let message = format!("`{text}` is a value: write it without parentheses");
				self.error(codes::NOT_CALLABLE, message, span);
				return None;
			}
		}
		let member = self.constructor_type(callee)?;
		self.conversion(body, member, arguments, span)
	}

	fn direct_call(
		&mut self,
		body: &mut Body<'tree>,
		callee: Option<Callee>,
		receiver: Option<Value>,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let passed;
		let (callee, arguments) = match callee {
			Some(Callee::Function(function)) if self.names_symbol(function) => {
				let target = self.foreign_call(body, function, arguments, span)?;
				passed = target.1;
				(self.record_call(target.0, span), &passed[..])
			}
			_ => (callee, arguments),
		};
		let callee = match callee {
			Some(Callee::Function(function)) => {
				let target =
					self.returned_instance(function, body, arguments, receiver.is_some(), span);
				if target != function {
					self.record_call(target, span)
				} else {
					callee
				}
			}
			_ => callee,
		};
		// A predicate can first be needed here. Know which fields it reads
		// before checking an argument that might replace an earlier one.
		if let Some(Callee::Function(function)) = callee
			&& (self.functions[function.0 as usize].is_predicate
				|| self.functions[function.0 as usize]
					.signature
					.as_ref()
					.is_some_and(|s| s.start.access.infers_changes()))
		{
			self.infer_signature(function, span)?;
		}
		if let Some(Callee::Function(function)) = callee {
			self.stays_in_renderer(function, span)?;
		}
		let entry = match callee {
			Some(Callee::Function(function)) => self.functions.get(function.0 as usize),
			_ => None,
		};
		if let Some(Callee::Function(function)) = callee
			&& let Some(forward) = entry
				.and_then(|e| e.signature.as_ref())
				.and_then(|s| s.forward.as_ref())
			&& let Type::Function(id) = forward.ty
			&& self.types.function(id).prints_arguments
		{
			let function = self.function_value(function, span)?;
			return self.indirect_call(body, function, arguments, span);
		}
		let function_name = entry
			.filter(|entry| entry.signature.is_some())
			.map(|entry| entry.name);
		let parameters: Vec<_> = entry
			.into_iter()
			.flat_map(FunctionEntry::parameters)
			.filter_map(|parameter| Some((parameter.parameter_name(), parameter.value_type?)))
			.collect();
		if let Some(Callee::Function(function)) = callee
			&& let Some(signature) = entry.and_then(|entry| entry.signature.as_ref())
			&& (signature.contract.access.returned().is_some()
				|| receiver.is_some()
				|| signature.variadic
				|| arguments
					.iter()
					.take(arguments.len().saturating_sub(1))
					.any(|&i| self.callback_candidate(body, i))
				|| arguments
					.iter()
					.any(|&index| syntax::supplied_argument(self.tree, index).is_some())
				|| (arguments.len() < parameters.len()
					&& signature.defaults.iter().any(Option::is_some)))
		{
			return self.nested(span, 1, |checker| {
				checker.bound_call(body, function, span, arguments, &parameters, receiver)
			});
		}
		let (mut values, effects) = match callee {
			Some(Callee::Builtin(_)) => self.console_arguments(body, arguments, callee, span),
			_ => self.arguments(body, arguments, &parameters, callee),
		};
		let callee = callee?;
		if let Callee::Function(_) = callee {
			let names = parameters.iter().map(|&(name, _)| name);
			self.argument_count(function_name?, span, arguments, names)?;
		}
		if !effects.completes {
			let prefix = values?.into_iter().map(|value| value.expression);
			return Some(Value::stopped_operands(prefix, effects, span));
		}
		let callee = match (callee, values.as_deref()) {
			(Callee::Function(function), Some(arguments)) => {
				Callee::Function(self.with_callback_effects(function, arguments, span)?)
			}
			_ => callee,
		};
		let called = match callee {
			Callee::Builtin(_) => Some((Type::Void, CallFact::Result(None))),
			Callee::Function(function) => self.function_call(function, span, body, values.as_mut()),
		};
		let kind = ExpressionKind::Call {
			callee,
			arguments: values?.into_iter().map(|value| value.expression).collect(),
		};
		let (value_type, result) = called?;
		body.stops_at(value_type, span);
		Some(Value::new(kind, value_type, span).called(result, effects))
	}

	/// Keep the argument values off the recursive path through predicate bodies.
	pub fn arguments(
		&mut self,
		body: &mut Body<'tree>,
		arguments: &[usize],
		parameters: &[(&str, Type)],
		callee: Option<Callee>,
	) -> (Option<Vec<Value>>, Effects) {
		self.call_arguments(body, arguments, parameters, callee, None)
	}

	/// An argument can invalidate an earlier compound operand. Keep the
	/// selection open across all the inputs, including a variadic tail.
	pub(crate) fn after_arguments<'a>(
		&mut self,
		body: &mut Body<'tree>,
		held: impl IntoIterator<Item = &'a Expression>,
		check: impl FnOnce(&mut Self, &mut Body<'tree>) -> Option<Value>,
	) -> Option<Value> {
		body.selecting(|body, mark| {
			let next = check(self, body)?;
			for previous in held {
				self.check_held(body, previous, mark, next.span())?;
			}
			Some(next)
		})
	}

	fn call_arguments(
		&mut self,
		body: &mut Body<'tree>,
		arguments: &[usize],
		parameters: &[(&str, Type)],
		callee: Option<Callee>,
		contract: Option<&Contract>,
	) -> (Option<Vec<Value>>, Effects) {
		let mut values = Some(Vec::with_capacity(arguments.len()));
		let mut effects = Effects::NONE;
		for (position, &argument) in arguments.iter().enumerate() {
			let wants = parameters
				.get(position)
				.map_or(Wants::Operand, |&(_, expected)| Wants::Type(expected));
			let read = |checker: &mut Self, body: &mut Body<'tree>| {
				if contract.is_some_and(|c| c.access.dependent(position).is_some()) {
					checker.reference_argument(body, argument, wants)
				} else {
					checker.argument(body, argument, wants, callee, position)
				}
			};
			let value = if position > 0
				&& let Some(held) = &values
			{
				self.after_arguments(
					body,
					held.iter().map(|value: &Value| &value.expression),
					read,
				)
			} else {
				read(self, body)
			};
			match (value, &mut values) {
				(Some(value), Some(values)) => {
					let declared = match callee {
						Some(Callee::Function(function)) => {
							let signature = self.functions[function.0 as usize].signature.as_ref();
							signature.map(|signature| &signature.contract)
						}
						_ => contract,
					};
					if !declared.is_some_and(|contract| contract.access.takes(position)) {
						self.check_borrowed_input(body, &value);
					}
					effects = effects.then(value.effects);
					values.push(value);
					if !effects.completes {
						break;
					}
				}
				_ => values = None,
			}
		}
		for value in values.iter_mut().flatten() {
			self.measure(body, value);
		}
		(values, effects)
	}

	fn conversion(
		&mut self,
		body: &mut Body<'tree>,
		destination: Type,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let name = self.type_name(destination);
		let wants = match destination {
			Type::Tagged(id) => Wants::Type(self.member_argument(id, span)?),
			Type::BigInt => Wants::NumericOperand(None),
			Type::Integer(target) if target.base.is_wide() => {
				self.numeric_operand(Wants::Type(destination))
			}
			_ => Wants::Operand,
		};
		let argument = self.single_argument(&name, span, arguments, "value")?;
		let value = self.argument(body, argument, wants, None, 0)?;
		if !value.effects.completes {
			return Some(value.at(span));
		}
		if let Type::Tagged(id) = destination {
			return Some(Value::tag(id, Some(value), span));
		}
		if let Type::Integer(integer) = destination
			&& let Some(Type::Fields(id)) = self.without_none(value.value_type())
		{
			let value = self.present(value, &name)?;
			return self.flags_integer(value, id, integer, span);
		}
		if let Type::Integer(integer) = destination
			&& let Some(Type::Enumeration(id)) = self.without_none(value.value_type())
		{
			let value = self.present(value, &name)?;
			return self.enumeration_integer(&body.facts, value, id, integer, span);
		}
		match (destination, value.value_type()) {
			(Type::Integer(integer), _) => self.integer_conversion(body, integer, value, span),
			(Type::BigInt, _) => self.big_integer_conversion(value, span),
			(Type::Percentage, _) => self.percentage(value, span),
			(float @ (Type::Float | Type::Float32), source) if source.is_number() => {
				Some(value.into_float(float).at(span))
			}
			(Type::Float | Type::Float32, _) => {
				let source = self.describe(value.value_type());
				self.error(
					codes::TYPE_MISMATCH,
					format!("Cannot convert {source} to `{name}`: expected a number"),
					value.span(),
				);
				None
			}
			_ => {
				self.error(
					codes::NOT_CALLABLE,
					format!(
						"`{name}` does not define a conversion. Give a value of this type directly"
					),
					span,
				);
				None
			}
		}
	}

	fn argument(
		&mut self,
		body: &mut Body<'tree>,
		argument: usize,
		wants: Wants,
		callee: Option<Callee>,
		position: usize,
	) -> Option<Value> {
		if syntax::spread(self.tree, argument).is_some() {
			self.error(
				codes::INVALID_SPREAD,
				"Spread a collection only into a list, a variadic parameter, `push` or the `add` of a pool",
				self.span(argument),
			);
			return None;
		}
		if let View::Assignment { operator: None, .. } = syntax::view(self.tree, argument) {
			let span = self.span(argument);
			self.error(
				codes::UNKNOWN_ARGUMENT,
				"This call has no parameter with that name",
				span,
			);
			return None;
		}
		let value = if let Some(Callee::Function(function)) = callee {
			self.supplied_value(
				body,
				argument,
				wants,
				CallTarget::Functions(&[function]),
				position,
			)?
		} else {
			self.value(body, argument, wants)?
		};
		if matches!(callee, Some(Callee::Builtin(_))) {
			self.console_item(&value)?;
		}
		Some(value)
	}

	pub(crate) fn record_call(&mut self, function: FunctionId, span: SourceSpan) -> Option<Callee> {
		let position = function.0 as usize;
		self.read_function(position);
		let entry = &self.functions[position];
		// A default cannot depend on the signature or inferred result
		// that is waiting for its own type.
		if entry.result == ResultState::Pending
			&& (entry.signature.is_none() || (entry.is_checked && self.caller.is_none()))
		{
			if !self.initializer_calls_back(position) {
				self.error(
					codes::INFINITE_TYPE,
					"This default depends on its own unfinished signature",
					span,
				);
			}
			return None;
		}
		if !self.loops.is_rehearsal()
			&& let Some(caller) = self
				.caller
				.and_then(|caller| self.functions.get_mut(caller))
		{
			caller.callees.push(position);
		}
		Some(Callee::Function(function))
	}

	/// What a call calls, or `None` after an error.
	fn callee(&mut self, body: &mut Body<'tree>, callee: usize) -> Option<Callee> {
		let span = self.span(callee);
		match syntax::view(self.tree, callee) {
			View::Name(name) => {
				let text = self.text(name);
				if let Some(function) = self.function_named(text) {
					return self.record_call(function, span);
				}
				if let Some(owner) = self.method_owner
					&& (self.owned_function(owner, text).is_some()
						|| self
							.owned_template(owner, text)
							.is_some_and(|template| template.is_function()))
				{
					self.error(
						codes::UNQUALIFIED_METHOD,
						format!("Qualify `{text}` with `Self` or `self`"),
						span,
					);
					return None;
				}
				self.unknown_name(body, text, span);
				None
			}
			View::Access(operands) => self.builtin(body, operands, span),
			View::Invalid => None,
			_ => {
				self.error(
					codes::NOT_CALLABLE,
					"This expression cannot be called",
					span,
				);
				None
			}
		}
	}

	/// A call on `console` after resolving the receiver to the prelude.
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
			self.error(
				codes::UNKNOWN_MEMBER,
				"Choose log or error directly on console",
				span,
			);
			return None;
		};
		debug_assert!(self.sees_prelude(body, "console"));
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

	pub fn argument_count<'name>(
		&mut self,
		name: &str,
		span: SourceSpan,
		arguments: &[usize],
		mut parameters: impl ExactSizeIterator<Item = &'name str>,
	) -> Option<()> {
		let count = parameters.len();
		if let Some(missing) = parameters.nth(arguments.len()) {
			let message = format!("`{name}` needs an argument for `{missing}`: add it to the call");
			self.error(codes::MISSING_ARGUMENT, message, span);
			return None;
		}
		if let Some(&extra) = arguments.get(count) {
			let noun = if count == 1 { "argument" } else { "arguments" };
			self.error(
				codes::TOO_MANY_ARGUMENTS,
				format!("`{name}` takes {count} {noun}: remove this one"),
				self.span(extra),
			);
			return None;
		}
		Some(())
	}

	/// Once defaults begin, their errors are covered by the same signature
	/// as the body of the function.
	fn call_errors(
		&mut self,
		function: FunctionId,
		span: SourceSpan,
		body: &mut Body<'tree>,
	) -> Option<()> {
		self.infer_signature(function, span)?;
		let name = self.functions[function.0 as usize].name;
		// errors still inferred are on a cycle of calls, which gets `EFF020` unless they are none
		match self.functions.get(function.0 as usize)?.errors {
			ResultState::Known(Type::Never) | ResultState::Pending => {}
			ResultState::Known(errors) => self.fails(body, errors, Some(name), span)?,
			ResultState::Unread(_) | ResultState::Failed => return None,
		}
		Some(())
	}

	fn infer_signature(&mut self, function: FunctionId, span: SourceSpan) -> Option<()> {
		let entry = self.functions.get(function.0 as usize)?;
		let name = entry.name;
		// The errors of an `await` depend on the task that the body gives.
		let gives_task =
			matches!(entry.result, ResultState::Known(ty) if self.types.holds_task(ty));
		if (entry.is_inferred
			|| gives_task
			|| entry.is_predicate
			|| entry.infers_errors()
			|| entry
				.signature
				.as_ref()
				.is_some_and(|s| s.start.access.infers_changes())
			|| entry
				.signature
				.as_ref()
				.is_some_and(|s| s.contract.access.returned().is_some()))
			&& !entry.is_checked
		{
			// A chain of bodies checked on demand nests like code. Only an inferred
			// result can be replaced by a written type.
			let inferring = self.inferring;
			if entry.is_inferred {
				self.inferring = Some(name);
			}
			if self.enter(1, span) {
				self.check_function(function.0 as usize);
				self.depth -= 1;
			}
			self.inferring = inferring;
		}
		self.assume_access(function);
		Some(())
	}

	/// Read the body if needed, then apply the signature to the arguments.
	fn function_call(
		&mut self,
		function: FunctionId,
		span: SourceSpan,
		body: &mut Body<'tree>,
		values: Option<&mut Vec<Value>>,
	) -> Option<(Type, CallFact)> {
		self.infer_signature(function, span)?;
		let Some(values) = values else {
			self.call_errors(function, span, body)?;
			return None;
		};
		let access = &self.functions[function.0 as usize]
			.signature
			.as_ref()?
			.contract
			.access;
		if !access.requirements.is_empty() {
			self.supply_requirements(body, &access.clone(), values, span)?;
		}
		let fact = self.call_clauses(function, body, values, span, true)?;
		// an inferred result still pending is on a cycle of calls: its call stays silent, and
		// the function gets `EFF020` at the end
		match self.functions.get(function.0 as usize)?.result {
			ResultState::Known(result) => Some((result, fact)),
			ResultState::Unread(_) | ResultState::Pending | ResultState::Failed => None,
		}
	}

	/// Substitutes the arguments in a predicate, or proves the preconditions of a function
	/// and learns its guarantees.
	/// The value of the call is `result`, the value after those of the parameters: a new value
	/// of the caller when the function has guarantees and its result has a range in the facts.
	/// `None` after reporting a precondition that the call does not prove.
	pub(crate) fn call_clauses(
		&mut self,
		function: FunctionId,
		body: &mut Body<'tree>,
		values: &[Value],
		span: SourceSpan,
		ordinary: bool,
	) -> Option<CallFact> {
		let entry = self.functions.get(function.0 as usize)?;
		let (name, signature) = (entry.name, entry.signature.as_ref()?);
		// A condition kept by a signature, a clause or the body of a predicate, names only its
		// parameters, `result` and literals: an argument there is not saved as a test.
		let is_code = matches!(body.offsets, OffsetRule::Checked);
		let facts = &mut body.facts;
		// Only parameters with an interval receive values in the signature's facts.
		let inputs = values
			.iter()
			.zip(signature.parameters())
			.filter_map(|(value, parameter)| {
				let parameter = parameter.value_type?;
				Interval::tracked(parameter)?;
				Some((value, parameter))
			});
		let mut sides: Vec<_> = inputs
			.clone()
			.map(|(value, parameter)| {
				if parameter == Type::Boolean && !is_code {
					value.side()
				} else {
					value.saved(self, facts, parameter)
				}
			})
			.collect();
		signature
			.contract
			.append_fields(self, body, values, &mut sides)?;
		if entry.is_predicate {
			// On a cycle the condition is still unknown. Each participant gets its
			// diagnostic once all calls have been seen.
			let condition = signature.condition.as_ref()?.substitute(&sides);
			// The condition nests in its caller, one level for each of its parts: a chain of
			// predicates stays within the depth that the facts walk, and a predicate that
			// calls another twice cannot double its size at each step. The call itself has
			// already counted one level.
			return self.nested(span, condition.size() - 1, |_| {
				Some(CallFact::Predicate(condition))
			});
		}
		let result = match entry.result {
			ResultState::Known(ty) => ty,
			_ => Type::Never,
		};
		let contract = signature.contract.clone();
		let is_async = signature.start.is_async;
		let outcome = contract.require(self, body, &inputs.collect::<Vec<_>>(), &sides);
		self.report_call(outcome, name, span)?;
		if ordinary {
			self.check_arguments(body, values, |_, _| true)?;
			self.leaves_blocks(body, result, |checker, body| {
				checker.apply_access(body, &contract.access, values, span)
			})?;
			self.exclusive_call(body, &contract.access, values, Code::direct(function), span);
			if is_async {
				self.wait_for_call(body, None, values, span)?;
			}
			if values
				.iter()
				.any(|v| matches!(v.value_type(), Type::Function(_)))
			{
				let expected = self.functions[function.0 as usize]
					.parameters()
					.iter()
					.map(|p| p.value_type.unwrap_or(Type::Never))
					.collect::<Vec<_>>();
				self.forwarded_errors(body, values, &expected, span)?;
			}
			self.call_errors(function, span, body)?;
		}
		if body.starting(span).is_some() {
			return Some(CallFact::Result(None));
		}
		Some(contract.success(self, body, values, sides, result))
	}
}
