//! Refuses a blocking call that can wait (`CONC020`), for a target whose only thread has to receive
//! what the call waits for. An async function that never waits can still be called this way.

use std::collections::{HashMap, HashSet, VecDeque};

use fa_checker::{Diagnostic, Target, codes};
use fa_ir::{
	Builtin, Call, Callee, Constant, Function, FunctionId, Local, LocalId, Operand, Program,
	Statement, Type, Value,
};

use crate::ownership::{Site, spans, written, written_name};

/// What a statement runs.
#[derive(Clone, Copy)]
enum Called<'a> {
	Function(FunctionId),
	/// A place whose function is not known here, so it can wait.
	Value(&'a Local),
	Timer,
	/// What the platform or another task gives later.
	Other,
}

/// The list of errors is empty when the source of one is in a program that this build did not read.
pub(crate) fn check(
	program: &Program,
	sites: &[Option<Vec<Site>>],
	target: Target,
) -> Result<(), Vec<Diagnostic>> {
	let place = match target {
		// A page runs no test.
		Target::Web if program.tests.is_empty() => "a page",
		// Bun can keep the thread for a timer, but not for the network or another task.
		Target::Bun if program.functions.iter().any(|f| waits_for_other(f)) => "Bun",
		_ => return Ok(()),
	};
	let ids = || (0..).map(FunctionId).zip(&program.functions);
	if !ids().any(|(_, function)| function.body.all_statements().any(blocks)) {
		return Ok(());
	}
	let calls = Calls::new(program, target == Target::Web);
	let waits = calls.waits();
	let mut errors = Vec::new();
	for (id, function) in ids() {
		let mut refused = Vec::new();
		for statement in function.body.all_statements().filter(|s| blocks(s)) {
			let mut runs = calls.runs(id, statement).into_iter();
			let names = runs.find_map(|called| way(program, &waits, called));
			refused.extend(names.map(|names| (statement, names)));
		}
		if refused.is_empty() {
			continue;
		}
		let Some(sites) = &sites[id.index()] else {
			return Err(Vec::new());
		};
		let span = spans(program, id, sites);
		errors.extend(refused.into_iter().map(|(statement, names)| {
			let message = format!(
				"This call can wait{}, and {place} has no other thread: `await` it, or `start` a task",
				written_way(&names)
			);
			Diagnostic::error(message, span(statement)).with_code(codes::BLOCKING_WAIT)
		}));
	}
	errors.sort_by_key(|error| (error.span.start, error.span.end));
	errors.dedup_by_key(|error| (error.span.start, error.span.end));
	match errors.is_empty() {
		true => Ok(()),
		false => Err(errors),
	}
}

/// An action can stand behind another one, whose end needs the thread.
fn waits_for_other(function: &Function) -> bool {
	let waits = |statement: &Statement| {
		let call = statement.call();
		let is_kept = !matches!(statement, Statement::Start(_));
		call.is_some_and(|call| call.callee == Callee::Builtin(Builtin::TaskPark))
			|| is_kept && statement.start().is_some_and(|start| start.is_action)
	};
	let is_platform = function.is_async && function.platform().is_some();
	is_platform || function.body.all_statements().any(waits)
}

fn blocks(statement: &Statement) -> bool {
	statement.call().is_some_and(|call| call.blocks)
}

/// The program, with the values that each function gives to its locals and returns.
struct Calls<'a> {
	program: &'a Program,
	given: Vec<HashMap<LocalId, Vec<&'a Value>>>,
	returned: Vec<Vec<LocalId>>,
	/// Whether a timer needs the thread too.
	has_timers: bool,
}

impl<'a> Calls<'a> {
	fn new(program: &'a Program, has_timers: bool) -> Self {
		let mut calls = Self {
			program,
			given: Vec::new(),
			returned: Vec::new(),
			has_timers,
		};
		for function in &program.functions {
			let mut given: HashMap<_, Vec<_>> = HashMap::new();
			let mut returned = Vec::new();
			for statement in function.body.all_statements() {
				match statement {
					Statement::Declare {
						local,
						value: Some(value),
					} => given.entry(*local).or_default().push(value),
					Statement::Assign { place, value } if place.path.is_empty() => {
						given.entry(place.local).or_default().push(value);
					}
					Statement::Return(Some(operand)) => returned.extend(whole(operand)),
					_ => {}
				}
			}
			calls.given.push(given);
			calls.returned.push(returned);
		}
		calls
	}

	/// The next step of the shortest way from each function to a wait. A blocking call belongs to
	/// none: it has an error of its own.
	fn waits(&self) -> Vec<Option<Called<'a>>> {
		let functions = &self.program.functions;
		let mut waits = vec![None; functions.len()];
		let mut callers = vec![Vec::new(); functions.len()];
		let mut pending = VecDeque::new();
		for (id, function) in (0..).map(FunctionId).zip(functions) {
			if waits_for_other(function) {
				waits[id.index()] = Some(Called::Other);
				pending.push_back(id);
			}
			let statements = function.body.all_statements().filter(|s| !blocks(s));
			for called in statements.flat_map(|statement| self.runs(id, statement)) {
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

	/// What the statement runs: its callee or its destructor, then each plain function that it gives
	/// and those that such a function returns. They can start a task, which a blocking call runs to
	/// its end.
	fn runs(&self, id: FunctionId, statement: &'a Statement) -> Vec<Called<'a>> {
		let (mut runs, arguments) = match (statement, statement.start(), statement.call()) {
			(_, Some(start), _) => (vec![Called::Function(start.function)], &start.arguments[..]),
			(_, _, Some(call)) => (self.called(id, call), &call.arguments[..]),
			(
				Statement::Defer { destructor, .. }
				| Statement::DeferChild { destructor, .. }
				| Statement::Finalize { destructor, .. }
				| Statement::Drop {
					destructor: Some(destructor),
					..
				},
				..,
			) => (vec![Called::Function(*destructor)], &[][..]),
			_ => return Vec::new(),
		};
		let arguments = arguments.iter().filter_map(whole);
		let mut held = self.held(arguments.map(|local| (id, local)).collect()).0;
		let returned = |&id: &FunctionId| {
			let returned = self.returned[id.index()].iter();
			returned.map(move |local| (id, *local))
		};
		held.extend(self.held(held.iter().flat_map(returned).collect()).0);
		held.retain(|id| !self.program.function(*id).is_async);
		runs.extend(held.into_iter().map(Called::Function));
		runs
	}

	fn called(&self, id: FunctionId, call: &Call) -> Vec<Called<'a>> {
		match call.callee {
			Callee::Function(id) => vec![Called::Function(id)],
			Callee::Indirect(local) => {
				let (held, unknown) = self.held(vec![(id, local)]);
				let is_async = self.program.function(id).signature(local).is_async;
				match unknown.filter(|_| is_async) {
					Some(local) => vec![Called::Value(local)],
					None => held.into_iter().map(Called::Function).collect(),
				}
			}
			Callee::Builtin(Builtin::Sleep) if self.has_timers => vec![Called::Timer],
			Callee::Builtin(Builtin::TaskWait) if call.blocks => vec![Called::Other],
			Callee::Builtin(_) => Vec::new(),
		}
	}

	/// The functions that these locals can hold, with those that they keep, and the first local on
	/// the way that can hold another one.
	fn held(
		&self,
		mut pending: Vec<(FunctionId, LocalId)>,
	) -> (Vec<FunctionId>, Option<&'a Local>) {
		let mut seen = HashSet::new();
		let (mut held, mut unknown) = (Vec::new(), None);
		while let Some((id, local)) = pending.pop() {
			let declared = self.program.function(id).local(local);
			if !holds_function(&declared.value_type) || !seen.insert((id, local)) {
				continue;
			}
			let values = self.given[id.index()].get(&local).map_or(&[][..], |v| v);
			// Other code can give another function to a name.
			let mut is_known = declared.is_temporary() && !values.is_empty();
			for value in values {
				match value {
					Value::Use(operand) if let Some(local) = whole(operand) => {
						pending.push((id, local));
					}
					Value::Use(Operand::Constant(Constant::None)) => {}
					Value::Closure(function, kept) => {
						held.push(*function);
						pending.extend(kept.iter().filter_map(whole).map(|local| (id, local)));
					}
					Value::Call(call) => {
						is_known = false;
						pending.extend(
							call.arguments
								.iter()
								.filter_map(whole)
								.map(|local| (id, local)),
						);
						if let Callee::Function(callee) = call.callee {
							let returned = &self.returned[callee.index()];
							pending.extend(returned.iter().map(|local| (callee, *local)));
						}
					}
					_ => is_known = false,
				}
			}
			if !is_known {
				unknown = unknown.or(Some(declared));
			}
		}
		(held, unknown)
	}
}

/// The local whose whole value the operand reads.
fn whole(operand: &Operand) -> Option<LocalId> {
	let place = operand.place().filter(|place| place.path.is_empty())?;
	Some(place.local)
}

fn holds_function(ty: &Type) -> bool {
	let is_function = |ty: &Type| matches!(ty, Type::Function(_));
	ty.alternatives().iter().any(is_function)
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
			Called::Other => return Some(names),
		};
		names.extend((!name.starts_with('%')).then(|| written(name)));
	}
}

/// A long way keeps its start and its end.
fn written_way(names: &[&str]) -> String {
	match names {
		[] => String::new(),
		[first, second, third, _, _, .., last] => {
			format!(" (`{first}` → `{second}` → `{third}` → … → `{last}`)")
		}
		_ => format!(" (`{}`)", names.join("` → `")),
	}
}
