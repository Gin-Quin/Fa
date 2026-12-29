//! Refuses a blocking call that can wait (`CONC020`), for a target whose only thread is that of a
//! page. An async function that never waits can still be called this way.

use std::collections::VecDeque;

use fa_checker::{Diagnostic, codes};
use fa_ir::{
	Builtin, Callee, Function, FunctionId, Local, LocalId, Operand, Program, Statement, Type, Value,
};

use crate::ownership::{Site, span, written_name};

/// What a statement runs.
#[derive(Clone, Copy)]
enum Called<'a> {
	Function(FunctionId),
	/// A place whose function is not known here, so it can wait.
	Value(&'a Local),
	Timer,
}

/// The list of errors is empty when the source of one is in a program that this build did not read.
pub(crate) fn check(program: &Program, sites: &[Option<Vec<Site>>]) -> Result<(), Vec<Diagnostic>> {
	let mut blocking = Vec::new();
	for (id, function) in (0..).map(FunctionId).zip(&program.functions) {
		let statements = function.body.all_statements();
		blocking.extend(statements.filter(|s| blocks(s)).map(|s| (id, s)));
	}
	if blocking.is_empty() {
		return Ok(());
	}
	let waits = waits(program);
	let mut errors = Vec::new();
	for (id, statement) in blocking {
		let mut runs = runs(program, program.function(id), statement);
		let Some(names) = runs.find_map(|called| way(program, &waits, called)) else {
			continue;
		};
		let Some(sites) = &sites[id.index()] else {
			return Err(Vec::new());
		};
		let way = match names.is_empty() {
			true => String::new(),
			false => format!(" (`{}`)", names.join("` → `")),
		};
		let message = format!(
			"This call can wait{way}, and a page has no other thread: `await` it, or `start` a task"
		);
		let span = span(program, id, sites, statement);
		errors.push(Diagnostic::error(message, span).with_code(codes::BLOCKING_WAIT));
	}
	errors.sort_by_key(|error| (error.span.start, error.span.end));
	errors.dedup_by_key(|error| (error.span.start, error.span.end));
	match errors.is_empty() {
		true => Ok(()),
		false => Err(errors),
	}
}

fn blocks(statement: &Statement) -> bool {
	statement.call().is_some_and(|call| call.blocks)
}

/// The next step of the shortest way from each function to a wait. A blocking call belongs to none:
/// it has an error of its own.
fn waits(program: &Program) -> Vec<Option<Called<'_>>> {
	let mut waits = vec![None; program.functions.len()];
	let mut callers = vec![Vec::new(); program.functions.len()];
	let mut pending = VecDeque::new();
	for (id, function) in (0..).map(FunctionId).zip(&program.functions) {
		let statements = function.body.all_statements().filter(|s| !blocks(s));
		for called in statements.flat_map(|statement| runs(program, function, statement)) {
			if let Called::Function(callee) = called {
				callers[callee.index()].push(id);
			} else if waits[id.index()].is_none() {
				waits[id.index()] = Some(called);
				pending.push_back(id);
			}
		}
	}
	while let Some(callee) = pending.pop_front() {
		for caller in &callers[callee.index()] {
			if waits[caller.index()].is_none() {
				waits[caller.index()] = Some(Called::Function(callee));
				pending.push_back(*caller);
			}
		}
	}
	waits
}

/// What the statement runs: its callee, and each function that it gives and that never waits
/// itself. Such a function can start a task, which a blocking call runs to its end.
fn runs<'a>(
	program: &'a Program,
	function: &'a Function,
	statement: &'a Statement,
) -> impl Iterator<Item = Called<'a>> {
	let (called, arguments) = match (statement.start(), statement.call()) {
		(Some(start), _) => (Some(Called::Function(start.function)), &start.arguments[..]),
		(_, Some(call)) => (called(function, call.callee), &call.arguments[..]),
		_ => (None, &[][..]),
	};
	let given = arguments.iter().filter_map(|argument| {
		let place = argument.place().filter(|place| place.path.is_empty())?;
		let is_function = matches!(function.local(place.local).value_type, Type::Function(_));
		let held = is_function.then(|| held(function, place.local).1)??;
		(!program.function(held).is_async).then_some(Called::Function(held))
	});
	called.into_iter().chain(given)
}

fn called(function: &Function, callee: Callee) -> Option<Called<'_>> {
	match callee {
		Callee::Function(id) => Some(Called::Function(id)),
		Callee::Indirect(local) => match held(function, local) {
			// Other code can give another function to a name.
			(local, Some(held)) if local.is_temporary() => Some(Called::Function(held)),
			(held, _) => (function.signature(local).is_async).then_some(Called::Value(held)),
		},
		Callee::Builtin(Builtin::Sleep) => Some(Called::Timer),
		Callee::Builtin(_) => None,
	}
}

/// The local that a value comes from, and the function that its declaration gives it.
fn held(function: &Function, mut local: LocalId) -> (&Local, Option<FunctionId>) {
	loop {
		let declared = function
			.body
			.all_statements()
			.find_map(|statement| match statement {
				Statement::Declare { local: id, value } if *id == local => value.as_ref(),
				_ => None,
			});
		let held = match declared {
			Some(Value::Use(Operand::Place(place))) if place.path.is_empty() => {
				local = place.local;
				continue;
			}
			Some(Value::Closure(id, _)) => Some(*id),
			_ => None,
		};
		return (function.local(local), held);
	}
}

/// The names that lead to a wait, without those that the source does not write.
fn way<'a>(
	program: &'a Program,
	waits: &[Option<Called<'a>>],
	mut called: Called<'a>,
) -> Option<Vec<&'a str>> {
	let mut names = Vec::new();
	loop {
		let name = match called {
			Called::Function(id) => {
				called = waits[id.index()]?;
				&program.function(id).name
			}
			Called::Value(local) => {
				names.extend((!local.is_temporary()).then(|| written_name(local)));
				return Some(names);
			}
			Called::Timer => {
				names.push("sleep");
				return Some(names);
			}
		};
		names.extend((!name.starts_with('%')).then_some(name.as_str()));
	}
}
