//! A task uses the places that its start lends to it until it ends, and an observer those of its
//! code. This pass follows who holds the handle of each one through the whole program, once every
//! function has its final code: a place cannot change, move or end while a task reads it, nor be
//! used while a task changes it. An observer only needs that the place stays.

mod callbacks;
mod calls;
mod code;
mod conversions;
mod derived;
mod effects;
mod numbers;
mod report;
mod rounds;
mod uses;
mod walk;

use std::collections::{BTreeMap, BTreeSet};

use fa_checker::{Diagnostic, SourceMap, cycles};
use fa_ir::{LocalId, Operand, Program, Reference, Statement, Value};

use super::flow::Point;
use super::notes::Site;
use super::value;
use crate::assembly::LimitedCalls;
use callbacks::Values;
pub(crate) use code::Root;
use code::{Code, Contents, Spot};
use effects::Effects;
use numbers::Modules;
use uses::Act;
use walk::{Known, Walk};

/// How a task or an observer uses a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Access {
	/// Nothing can change it meanwhile.
	Read,
	/// Nothing else can read it either.
	Change,
	/// An observer reads the place as it is when it runs.
	Follow,
	/// A block can change the place each time that the code waits.
	Rewrite,
}

impl Access {
	/// In the order of their numbers.
	const ALL: [Self; 4] = [Self::Read, Self::Change, Self::Follow, Self::Rewrite];

	/// Whether an observer uses the place, and not a task.
	fn is_observer(self) -> bool {
		matches!(self, Self::Follow | Self::Rewrite)
	}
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
	/// A task reads what the derived value of this parameter reads.
	Sources(LocalId),
}

impl Loan {
	/// The loan of a place that the code gives to the task or to the observer.
	fn given(spot: Spot, access: Access) -> Self {
		Self::Place {
			spot,
			access,
			by_name: false,
		}
	}

	/// What the task or the observer does with places that this function knows.
	fn access(&self) -> Option<Access> {
		match self {
			Self::Place { access, .. } => Some(*access),
			Self::Sources(_) => Some(Access::Read),
			Self::Held(_) => None,
		}
	}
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
	/// Those that it changes in a copy while it waits.
	copies: BTreeSet<Spot>,
	/// The values of the modules that it can read by their names.
	reads: Modules,
	result: BTreeSet<Loan>,
	/// The loans of the handles that it leaves in a parameter, in a module or in an unknown place.
	kept: BTreeMap<Holder, BTreeSet<Loan>>,
	/// Its parameters that hold a function which a task can call.
	started: BTreeSet<LocalId>,
	/// Those that hold a function which the rounds of a parallel loop call.
	shared: BTreeSet<LocalId>,
	/// The parts of its parameters and of the modules that the rounds of a parallel loop change.
	in_rounds: BTreeSet<Spot>,
	/// What it does to the values that every thread can reach.
	effects: Effects,
}

impl Summary {
	/// Whether both say the same to a call that doesn't know which function a value holds.
	fn is_same_by_value(&self, other: &Self) -> bool {
		self.started == other.started
			&& self.shared == other.shared
			&& self.in_rounds == other.in_rounds
			&& self.copies == other.copies
			&& self.effects == other.effects
			&& self.changed_parameters() == other.changed_parameters()
	}

	/// Its parameters that it changes. A closure receives there the places that it captured.
	fn changed_parameters(&self) -> BTreeSet<LocalId> {
		let changed = self.changes.iter().filter_map(|spot| match spot.root {
			Root::Local(local) => Some(local),
			Root::Module(_) => None,
		});
		changed.collect()
	}

	/// How it changes one of these parts.
	fn act(&self, changed: &Spot) -> Act {
		match self.copies.contains(changed) {
			true => Act::ChangeCopy,
			false => Act::Change,
		}
	}
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Problem {
	/// The statement uses a place that a task changes, or changes a place that a task reads. It
	/// can also move a place that an observer follows.
	Used,
	/// The name of a slice gets another one, and an observer reads the bounds there.
	Renamed,
	/// A block can change the place while the task uses it.
	Rewritten,
	/// The place does not show its changes before the end of the call, and an observer follows it.
	Copied,
	/// The same for a value of a module, which other tasks can read.
	Unseen,
	/// The task or the observer can last longer than the place.
	Outlived,
	/// A function used as a value keeps something that uses its own parameter. The code that calls
	/// it does not see that.
	Hidden,
	/// A task without a handle can last longer than any place.
	Detached,
	/// The call lends its own copy of the value, with the type of the parameter.
	Converted,
	/// A task can call the function, whose failure would arrive nowhere.
	Failing,
	/// Other tasks can change this value of a module while the task uses it.
	Shared,
	/// A change above the place can take it away while an observer follows it.
	Removed,
	/// A round changes a place that does not belong to it.
	RoundChange,
	/// A function that a round calls, or a task that it starts, can change this value of a module.
	RoundCallee,
	/// A round looks at a place that another one can change.
	RoundRead,
	/// A round gives another place to a reference that they share.
	RoundName,
	/// The rounds change a value that an observer can follow.
	RoundSignal,
	/// A round uses the tasks or the observers of one thread.
	RoundThread,
	/// The rounds of a callee call a function that changes this place.
	RoundFunction,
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
	limited: &[LimitedCalls],
	sites: &[Option<Vec<Site>>],
	map: &SourceMap,
) -> Result<(), Vec<Diagnostic>> {
	let mut statements = (program.functions.iter()).flat_map(|f| f.body.all_statements());
	let needs_check = |statement: &Statement| {
		let is_parallel = matches!(
			statement,
			Statement::Loop {
				parallel: Some(_),
				..
			}
		);
		is_parallel || statement.start().is_some() || statement.observation().is_some()
	};
	if !statements.any(needs_check) {
		return Ok(());
	}
	let calls = program.functions.iter().map(|function| {
		let calls = function
			.references()
			.filter_map(|reference| match reference {
				Reference::Function(callee) => Some(callee.index()),
				Reference::Module(_) => None,
			});
		calls.collect()
	});
	let calls: Vec<Vec<_>> = calls.collect();
	let mut callers = vec![BTreeSet::new(); calls.len()];
	for (caller, calls) in calls.iter().enumerate() {
		for &callee in calls {
			callers[callee].insert(caller);
		}
	}
	let (cycles, order) = cycles(calls.len(), |function| &calls[function]);
	let functions = program.functions.iter().zip(cycles);
	let mut contents = Contents::default();
	let mut codes: Vec<_> = functions
		.map(|(function, cycle)| Code::new(program, function, cycle, &mut contents))
		.collect();
	let has_rounds = codes.iter().any(Code::is_parallel);
	codes
		.iter_mut()
		.for_each(|code| code.has_rounds = has_rounds);
	for function in &program.functions {
		for statement in function.body.all_statements() {
			if let Some(Value::Closure(id, captures)) = value(statement) {
				let captures = (0..).map(LocalId).zip(captures);
				let borrows = captures.filter(|(_, capture)| matches!(capture, Operand::Borrow(_)));
				let code = &mut codes[id.index()];
				code.is_value = true;
				code.borrows.extend(borrows.map(|(parameter, _)| parameter));
			}
		}
	}
	name_places(&mut codes, &order);
	derived::name_sources(&mut codes, &order);
	let derivations = derived::derivations(&codes);
	for (caller, function) in program.functions.iter().enumerate() {
		for reference in function.references() {
			if let Reference::Module(module) = reference
				&& let Some(&compute) = derivations.get(&module)
			{
				callers[compute].insert(caller);
			}
		}
	}
	let mut summaries = vec![Summary::default(); codes.len()];
	let mut refusals: Vec<_> = codes.iter().map(|_| Vec::new()).collect();
	let mut ranks = vec![0; order.len()];
	(order.iter().enumerate()).for_each(|(rank, &function)| ranks[function] = rank);
	let values = Values::new(&codes);
	let mut askers = vec![BTreeSet::new(); codes.len()];
	let mut changes = BTreeSet::new();
	let mut wants_changes = BTreeSet::new();
	let mut round: BTreeSet<_> = (0..order.len()).collect();
	while !round.is_empty() {
		// A function waits for the next round only when it comes before the one that changes.
		let mut next = BTreeSet::new();
		while let Some(rank) = round.pop_first() {
			let function = order[rank];
			let known = Known {
				codes: &codes,
				values: &values,
				derivations: &derivations,
				summaries: &summaries,
				changed: &changes,
			};
			let (summary, found, asked) = Walk::run(known, &limited[function], function);
			refusals[function] = found;
			for callee in asked.functions {
				askers[callee.index()].insert(rank);
			}
			wants_changes.extend(asked.changes.then_some(rank));
			let mut changed = Vec::new();
			if !summary.is_same_by_value(&summaries[function]) {
				changed.extend(&askers[function]);
			}
			if summary != summaries[function] {
				let count = changes.len();
				changes.extend(summary.changes.iter().filter_map(|spot| match spot.root {
					Root::Module(module) => Some(module),
					Root::Local(_) => None,
				}));
				if changes.len() > count {
					changed.extend(&wants_changes);
				}
				summaries[function] = summary;
				changed.extend(callers[function].iter().map(|&caller| ranks[caller]));
			}
			let (before, after): (Vec<_>, _) =
				changed.into_iter().partition(|&other| other <= rank);
			next.extend(before);
			round.extend::<Vec<_>>(after);
		}
		round = next;
	}
	for (function, refusals) in refusals.iter_mut().enumerate() {
		refusals.retain(|refusal| is_certain(&codes, &summaries, function, refusal));
	}
	report::errors(&codes, &refusals, sites, map)
}

/// Finds the place that each name stands for, and those that name a slice given by a function.
fn name_places(codes: &mut [Code<'_>], order: &[usize]) {
	let mut slicing = BTreeSet::new();
	loop {
		let known = slicing.len();
		for &function in order {
			codes[function].follow_names(&slicing);
			slicing.extend(codes[function].returns_slice().then_some(function));
		}
		if slicing.len() == known {
			break;
		}
	}
	// Only the code around a local function knows which of the places that it gives are the same.
	for &function in order.iter().rev() {
		let code = &mut codes[function];
		let mut parameters = code.function.parameters().iter();
		if parameters.any(|parameter| parameter.is_shared) {
			code.follow_names(&slicing);
		}
		for (callee, parameter, spot) in code.shared_places() {
			codes[callee.index()].name(parameter, spot);
		}
	}
}

/// Whether some code reads or changes the value of a module that the refusal names. The entry runs
/// once, so for a task its own uses are in the order of its statements.
fn is_certain(
	codes: &[Code<'_>],
	summaries: &[Summary],
	function: usize,
	refusal: &Refusal,
) -> bool {
	let (Problem::Shared | Problem::Unseen | Problem::Removed, Some(spot)) =
		(refusal.problem, &refusal.spot)
	else {
		return true;
	};
	let Some(module) = codes[function].module(spot.root) else {
		return true;
	};
	if refusal.problem == Problem::Unseen {
		let mut functions = codes.iter().filter(|code| !code.exposes_modules());
		return functions.any(|code| {
			let mut names = code.function.references();
			names.any(|name| name == Reference::Module(module))
		});
	}
	(codes.iter().zip(summaries).enumerate()).any(|(other, (code, summary))| {
		let is_own = other == function && code.exposes_modules();
		(summary.changes.iter())
			.filter(|change| code.module(change.root) == Some(module))
			.any(|change| match refusal.problem {
				Problem::Shared => !is_own,
				_ => change.removes(spot),
			})
	})
}
