use std::collections::HashSet;
use std::fmt::{self, Display, Formatter};

use crate::walk::{Step, walk};
use crate::*;

mod flow;
mod types;

use flow::Flow;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rule {
	UniqueFunctionNames,
	EntryExists,
	UniqueLocalNames,
	NoVoidLocal,
	ValidRange,
	DeclaredOnce,
	UsedInScope,
	AssignedBeforeRead,
	OperandTypes,
	ResultType,
	OverflowOnArithmeticOnly,
	BooleanCondition,
	KnownCallee,
	CallArguments,
	CallResult,
	UniqueLabels,
	LabelInScope,
	NothingAfterExit,
	ReturnValue,
	AlwaysReturns,
}

impl Display for Rule {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		write!(output, "{self:?}")
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationError {
	pub rule: Rule,
	pub function: Option<FunctionId>,
	pub message: String,
}

/// Check every function in source order, including statements after an exit.
pub fn validate(program: &Program) -> Result<(), Vec<ValidationError>> {
	let mut errors = Vec::new();
	if program.functions.get(program.entry.index()).is_none() {
		errors.push(ValidationError {
			rule: Rule::EntryExists,
			function: None,
			message: format!("entry refers to missing function {}", program.entry.0),
		});
	}
	let mut names = HashSet::new();
	for (index, function) in program.functions.iter().enumerate() {
		let mut validator = Validator {
			program,
			function,
			identifier: FunctionId(index as u32),
			errors: &mut errors,
			declared: HashSet::new(),
			names: HashSet::new(),
			labels: HashSet::new(),
			flow: Flow::default(),
		};
		if !names.insert(&function.name) {
			validator.report(
				Rule::UniqueFunctionNames,
				format!("duplicate function {:?}", function.name),
			);
		}
		validator.validate();
	}
	if errors.is_empty() {
		Ok(())
	} else {
		Err(errors)
	}
}

struct Validator<'program, 'errors> {
	program: &'program Program,
	function: &'program Function,
	identifier: FunctionId,
	errors: &'errors mut Vec<ValidationError>,
	declared: HashSet<LocalId>,
	names: HashSet<&'program str>,
	labels: HashSet<Label>,
	flow: Flow,
}

impl<'program> Validator<'program, '_> {
	fn report(&mut self, rule: Rule, message: impl Into<String>) {
		self.errors.push(ValidationError {
			rule,
			function: Some(self.identifier),
			message: message.into(),
		});
	}

	fn validate(&mut self) {
		self.signature();
		for step in walk(&self.function.body) {
			match step {
				Step::Statement(statement) => self.statement(statement),
				Step::Else(_) => self.flow.other_branch(),
				Step::End => self.flow.end(),
			}
		}
		for (index, local) in self
			.function
			.locals
			.iter()
			.enumerate()
			.skip(self.function.parameter_count)
		{
			if !self.declared.contains(&LocalId(index as u32)) {
				self.local_type(local);
				self.report(
					Rule::DeclaredOnce,
					format!("missing declaration of {:?}", local.name),
				);
			}
		}
		if self.function.result != Type::Void && self.flow.completes() {
			self.report(
				Rule::AlwaysReturns,
				"function can end without returning a value",
			);
		}
	}

	fn signature(&mut self) {
		let function = self.function;
		if self.identifier == self.program.entry
			&& (function.result != Type::Void || function.parameter_count != 0)
		{
			self.report(
				Rule::EntryExists,
				"entry must take no parameters and return Void",
			);
		}
		if function.parameter_count > function.locals.len() {
			self.report(Rule::DeclaredOnce, "more parameters than locals");
		}
		for index in 0..function.parameter_count.min(function.locals.len()) {
			let parameter = LocalId(index as u32);
			self.declare(parameter);
			self.flow.assign(parameter);
		}
		self.range(function.result);
	}

	fn local_type(&mut self, local: &'program Local) {
		if !self.names.insert(&local.name) {
			self.report(
				Rule::UniqueLocalNames,
				format!("duplicate local {:?}", local.name),
			);
		}
		if local.value_type == Type::Void {
			self.report(
				Rule::NoVoidLocal,
				format!("local {:?} has type Void", local.name),
			);
		}
		self.range(local.value_type);
	}

	fn range(&mut self, value_type: Type) {
		if let Type::Integer(range) = value_type
			&& range.minimum > range.maximum
		{
			self.report(
				Rule::ValidRange,
				format!("minimum exceeds maximum in {value_type}"),
			);
		}
	}

	fn statement(&mut self, statement: &Statement) {
		if !self.flow.completes() {
			self.report(
				Rule::NothingAfterExit,
				"statement follows an unconditional exit",
			);
		}
		match statement {
			Statement::Declare { local, value } => {
				let target = self.declare(*local);
				if let Some(value) = value {
					self.value(value, target);
					self.flow.assign(*local);
				}
			}
			Statement::Assign { local, value } => {
				let target = self.local(*local, false);
				self.value(value, target);
				self.flow.assign(*local);
			}
			Statement::Call(call) => {
				self.call(call, false);
			}
			Statement::If { condition, .. } => {
				if self
					.operand(condition)
					.is_some_and(|given| given != Type::Boolean)
				{
					self.report(Rule::BooleanCondition, "if requires a Boolean");
				}
				self.flow.branch();
			}
			Statement::Loop { label, .. } => {
				if !self.labels.insert(*label) {
					self.report(
						Rule::UniqueLabels,
						format!("duplicate loop label @{}", label.0),
					);
				}
				self.flow.start_loop(*label);
			}
			Statement::Break(label) | Statement::Continue(label) => {
				if !self
					.flow
					.jump(*label, matches!(statement, Statement::Break(_)))
				{
					self.report(
						Rule::LabelInScope,
						format!("no enclosing loop @{}", label.0),
					);
				}
			}
			Statement::Return(value) => {
				self.return_value(value.as_ref());
				self.flow.exit();
			}
		}
	}

	fn declare(&mut self, identifier: LocalId) -> Option<Type> {
		let Some(local) = self.function.locals.get(identifier.index()) else {
			self.missing(identifier);
			return None;
		};
		if self.declared.insert(identifier) {
			self.local_type(local);
			self.flow.declare(identifier);
		} else {
			self.report(
				Rule::DeclaredOnce,
				format!("redeclaration of {:?}", local.name),
			);
			if !self.flow.in_scope(identifier) {
				self.flow.declare(identifier);
			}
		}
		Some(local.value_type)
	}

	fn missing(&mut self, identifier: LocalId) {
		self.report(Rule::UsedInScope, format!("missing local {}", identifier.0));
	}

	fn local(&mut self, identifier: LocalId, read: bool) -> Option<Type> {
		let Some(local) = self.function.locals.get(identifier.index()) else {
			self.missing(identifier);
			return None;
		};
		if !self.flow.in_scope(identifier) {
			self.report(
				Rule::UsedInScope,
				format!("{:?} is out of scope", local.name),
			);
		} else if read && !self.flow.assigned(identifier) {
			self.report(
				Rule::AssignedBeforeRead,
				format!("{:?} may be unassigned", local.name),
			);
		}
		Some(local.value_type)
	}
}
