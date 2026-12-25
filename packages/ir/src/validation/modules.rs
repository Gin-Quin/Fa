//! An entry can only add bindings, at its outer level. Check a called body
//! with the bindings available at the first possible call from that entry.

use std::collections::HashSet;

use super::{Rule, ValidationError};
use crate::walk::{Step, walk};
use crate::{Callee, FunctionId, Program, Statement, Value};

pub(super) fn check(program: &Program, errors: &mut Vec<ValidationError>) {
	for entry in std::iter::once(program.entry).chain(program.tests.iter().map(|t| t.function)) {
		let mut available = HashSet::new();
		let mut visited = HashSet::new();
		let mut pending = Vec::new();
		for step in walk(&program.function(entry).body) {
			let Step::Statement(statement) = step else {
				continue;
			};
			if let Statement::Expose { initializer, .. } = statement {
				available.insert(*initializer);
			}
			inspect(program, entry, statement, &available, &mut pending, errors);
			while let Some(function) = pending.pop() {
				if !visited.insert(function) {
					continue;
				}
				for step in walk(&program.function(function).body) {
					if let Step::Statement(statement) = step {
						inspect(
							program,
							function,
							statement,
							&available,
							&mut pending,
							errors,
						);
					}
				}
			}
		}
	}
}

fn inspect(
	program: &Program,
	function: FunctionId,
	statement: &Statement,
	available: &HashSet<FunctionId>,
	pending: &mut Vec<FunctionId>,
	errors: &mut Vec<ValidationError>,
) {
	if let Some(call) = statement.call()
		&& let Callee::Function(id) = call.callee
	{
		pending.push(id);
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
				let name = &program.function(*id).name;
				errors.push(ValidationError {
					rule: Rule::ValidFunction,
					function: Some(function),
					message: format!("module binding `{name}` can be read before it is exposed"),
				});
			}
			Value::Closure(id, _) => pending.push(*id),
			_ => {}
		}
	}
}
