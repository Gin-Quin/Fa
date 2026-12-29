//! An entry can only add bindings, at its outer level. Check a called body
//! with the bindings available at the first possible call from that entry. An entry with bindings
//! runs once, so nothing calls it.

use std::collections::HashSet;

use super::{Rule, ValidationError};
use crate::walk::{Step, walk};
use crate::{Callee, FunctionId, ModuleId, Program, Statement, Value};

pub(super) fn check(program: &Program, errors: &mut Vec<ValidationError>) {
	for entry in std::iter::once(program.entry).chain(program.tests.iter().map(|t| t.function)) {
		let mut available = HashSet::new();
		let mut visited = HashSet::new();
		let mut pending = Vec::new();
		for step in walk(&program.function(entry).body) {
			let Step::Statement(statement) = step else {
				continue;
			};
			if let Statement::Expose { module, .. } = statement {
				available.insert(*module);
			}
			inspect(entry, statement, &available, &mut pending, errors);
			while let Some(function) = pending.pop() {
				if !visited.insert(function) {
					continue;
				}
				if exposes(program, function) {
					errors.push(ValidationError {
						rule: Rule::ValidFunction,
						function: Some(function),
						message: "an entry that exposes module values is called".into(),
					});
				}
				if let Some(foreign) = program.function(function).foreign() {
					pending.extend(foreign.callbacks());
				}
				for step in walk(&program.function(function).body) {
					if let Step::Statement(statement) = step {
						inspect(function, statement, &available, &mut pending, errors);
					}
				}
			}
		}
	}
}

fn exposes(program: &Program, function: FunctionId) -> bool {
	let statements = &program.function(function).body.statements;
	(statements.iter()).any(|statement| matches!(statement, Statement::Expose { .. }))
}

fn inspect(
	function: FunctionId,
	statement: &Statement,
	available: &HashSet<ModuleId>,
	pending: &mut Vec<FunctionId>,
	errors: &mut Vec<ValidationError>,
) {
	if let Some(call) = statement.call()
		&& let Callee::Function(id) = call.callee
	{
		pending.push(id);
	}
	if let Statement::Start(start)
	| Statement::Declare {
		value: Some(Value::Start(start)),
		..
	}
	| Statement::Assign {
		value: Value::Start(start),
		..
	} = statement
	{
		pending.push(start.function);
		pending.extend(start.destructor);
	}
	if let Statement::Drop {
		destructor: Some(id),
		..
	}
	| Statement::Defer { destructor: id, .. }
	| Statement::DeferChild { destructor: id, .. }
	| Statement::Finalize { destructor: id, .. } = statement
	{
		pending.push(*id);
	}
	if let Statement::Declare {
		value: Some(value), ..
	}
	| Statement::Assign { value, .. } = statement
	{
		match value {
			Value::Module(id) if !available.contains(id) => {
				errors.push(ValidationError {
					rule: Rule::ValidFunction,
					function: Some(function),
					message: format!("module value {} can be read before it is exposed", id.0),
				});
			}
			Value::Closure(id, _) => pending.push(*id),
			_ => {}
		}
	}
}
