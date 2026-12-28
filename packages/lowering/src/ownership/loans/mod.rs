//! A task uses the places that its start lends to it until it ends, and an observer those of its
//! code. This pass follows who holds the handle of each one through the whole program, once every
//! function has its final code: a place cannot change, move or end while a task reads it, nor be
//! used while a task changes it. An observer only needs that the place stays.

mod callbacks;
mod calls;
mod code;
mod report;
mod uses;
mod walk;

use std::collections::{BTreeMap, BTreeSet};

use fa_checker::{Diagnostic, SourceMap};
use fa_ir::{Builtin, Callee, LocalId, Program, Reference, Statement};

use super::flow::Point;
use super::notes::Site;
use code::{Code, Root, Spot};
use walk::Walk;

/// How a task or an observer uses a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Access {
	/// Nothing can change it meanwhile.
	Read,
	/// Nothing else can read it either.
	Change,
	/// An observer reads the place as it is when it runs.
	Follow,
}

/// A place that a task or an observer uses.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Loan {
	Place {
		spot: Spot,
		access: Access,
		/// The code of the task names this value of a module: it does not come from its starter.
		by_name: bool,
	},
	/// What the handles inside this parameter use. Only the caller knows it.
	Held(LocalId),
}

/// The loans of the handles in one place, with the statement where each one began.
type Loans = BTreeMap<Loan, Point>;

/// The owner of a place with handles, or `None` for a place that the code cannot name.
type Holder = Option<Root>;

/// What a call does with handles, and the places that it changes.
#[derive(Clone, Default, PartialEq)]
struct Summary {
	/// The parts of the modules and of its mutable parameters that it changes. For the entry, those
	/// of the modules are its own locals.
	changes: BTreeSet<Spot>,
	result: BTreeSet<Loan>,
	/// The loans of the handles that it leaves in a parameter, in a module or in an unknown place.
	kept: BTreeMap<Holder, BTreeSet<Loan>>,
	/// Its parameters that hold a function which a task can call.
	started: BTreeSet<LocalId>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Problem {
	/// The statement uses a place that a task changes, or changes a place that a task reads. It
	/// can also move a place that an observer follows.
	Used,
	/// The place does not show its changes before the end of the call, and an observer follows it.
	Copied,
	/// The task or the observer can last longer than the place.
	Outlived,
	/// A task without a handle can last longer than any place.
	Detached,
	/// The call lends its own copy of the value, with the type of the parameter.
	Converted,
	/// A task can call the function, whose failure would arrive nowhere.
	Failing,
	/// Other tasks can change this value of a module while the task uses it.
	Shared,
}

struct Refusal {
	problem: Problem,
	point: Point,
	/// The input that causes it, when it is one of them.
	input: Option<usize>,
	/// The place of the loan. A callee does not tell which of its own places it is.
	spot: Option<Spot>,
	access: Access,
	began: Point,
}

/// Refuses the uses of a place that conflict with a task. The list of errors is empty when the
/// source of one is in a program that this build did not read.
pub(crate) fn check(
	program: &Program,
	sites: &[Option<Vec<Site>>],
	map: &SourceMap,
) -> Result<(), Vec<Diagnostic>> {
	let mut statements = (program.functions.iter()).flat_map(|f| f.body.all_statements());
	if !statements.any(|statement| statement.start().is_some() || observes(statement)) {
		return Ok(());
	}
	let codes: Vec<_> = (program.functions.iter())
		.map(|function| Code::new(program, function))
		.collect();
	let mut callers = vec![Vec::new(); codes.len()];
	for (caller, code) in codes.iter().enumerate() {
		for reference in code.function.references() {
			if let Reference::Function(callee) = reference {
				callers[callee.index()].push(caller);
			}
		}
	}
	let mut summaries = vec![Summary::default(); codes.len()];
	let mut refusals: Vec<_> = codes.iter().map(|_| Vec::new()).collect();
	let mut pending: BTreeSet<_> = (0..codes.len()).collect();
	while let Some(function) = pending.pop_first() {
		let (summary, found) = Walk::run(&codes[function], &summaries);
		refusals[function] = found;
		if summary.started != summaries[function].started {
			// A function that is called through a value has callers that nothing lists.
			pending.extend(0..codes.len());
		}
		if summary != summaries[function] {
			summaries[function] = summary;
			pending.extend(&callers[function]);
		}
	}
	for (function, refusals) in refusals.iter_mut().enumerate() {
		refusals.retain(|refusal| {
			refusal.problem != Problem::Shared || is_changed(&codes, &summaries, function, refusal)
		});
	}
	report::errors(&codes, &refusals, sites, map)
}

/// Whether the statement gives its code to an observer.
fn observes(statement: &Statement) -> bool {
	let callee = statement.call().map(|call| call.callee);
	matches!(
		callee,
		Some(Callee::Builtin(
			Builtin::ObserverWatch | Builtin::ObserverDerive
		))
	)
}

/// Whether the code of another task can change the value of a module that the refusal names. The
/// entry runs once, so its own changes are in the order of its statements.
fn is_changed(
	codes: &[Code<'_>],
	summaries: &[Summary],
	function: usize,
	refusal: &Refusal,
) -> bool {
	let module = (refusal.spot.as_ref()).and_then(|spot| codes[function].module(spot.root));
	(codes.iter().zip(summaries).enumerate()).any(|(other, (code, summary))| {
		let is_entry = code.exposes_modules();
		(other != function || !is_entry)
			&& (summary.changes.iter()).any(|spot| code.module(spot.root) == module)
	})
}
