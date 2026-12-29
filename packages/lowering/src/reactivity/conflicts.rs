//! Refuses a `watch` block that changes what it reads (`REA003`). The check follows the code of
//! each block through the functions that it runs, with what their names stand for.

use std::collections::VecDeque;
use std::rc::Rc;

use fa_checker::{Diagnostic, codes};
use fa_ir::{
	Builtin, Call, Callee, FunctionId, LocalId, Operand, Ownership, Place, Program, SourceStep,
	Statement, Value,
};
use rustc_hash::FxHashMap as HashMap;

use super::code::{Access, Code, Selections, is_selection, selections};
use super::frame::{Closure, Frame, Meaning, Modules, Spot};
use super::parts::{Part, Reach};
use super::sources::{import, reaching};
use crate::ownership::{Site, spans, written_name};

/// How many times one block enters the same function, so its check costs at most this number of
/// readings of the code that it reaches. A recursive function can name ever deeper parts of a place
/// or give itself ever new functions. An error missed there breaks nothing: a run never restarts
/// its own block.
const ENTRIES: usize = 16;

/// The file of the library that holds the instances on a display. Its blocks read the values that
/// the functions of a renderer make it change, and the code of the program has nothing to repair.
const INSTANCES: &str = "std/ui/Element.display.fa";

/// Refuses the changes that would run their own block again. The list of errors is empty when the
/// source of one is in a program that this build did not read.
pub(crate) fn check(program: &Program, sites: &[Option<Vec<Site>>]) -> Result<(), Vec<Diagnostic>> {
	if !super::has_observers(program) {
		return Ok(());
	}
	let mut observers = Observers::new(program);
	let mut errors = Vec::new();
	for block in observers.declare() {
		for (change, read) in Run::new(&mut observers, block).conflicts() {
			let written = |cause: Cause| {
				let sites = sites[cause.function.index()].as_ref()?;
				Some(spans(program, cause.function, sites)(cause.statement))
			};
			let (Some(changed), Some(read_at)) = (written(change.cause), written(read.cause))
			else {
				return Err(Vec::new());
			};
			let place = name(program, &change.spot, &read.spot);
			let message = format!("This `watch` block changes {place} that it reads");
			let error = Diagnostic::error(message, changed).with_code(codes::CHANGED_DEPENDENCY);
			errors.push(match changed == read_at {
				true => error,
				false => error.with_related(read_at, "It reads the value here"),
			});
		}
	}
	errors.sort_by_key(|error| (error.span.start, error.span.end));
	errors.dedup_by_key(|error| (error.span.start, error.span.end));
	match errors.is_empty() {
		true => Ok(()),
		false => Err(errors),
	}
}

/// The observers of the program, with the code of each function that they run. The pass reads other
/// ones: it comes after statements without a site are added.
struct Observers<'a> {
	program: &'a Program,
	selections: Selections,
	codes: HashMap<FunctionId, Rc<Code<'a>>>,
	modules: Rc<Modules>,
	/// Whether each function can name a value of a module.
	names_module: Vec<bool>,
	/// The code of the derived values, by the local that holds each one.
	derived: HashMap<(FunctionId, LocalId), Rc<Closure>>,
}

impl<'a> Observers<'a> {
	fn new(program: &'a Program) -> Self {
		let mut observers = Self {
			program,
			selections: selections(program),
			codes: HashMap::default(),
			modules: Rc::default(),
			names_module: reaching(program, |statement| import(statement).is_some()),
			derived: HashMap::default(),
		};
		let mut modules = Modules::default();
		for (id, function) in (0..).map(FunctionId).zip(&program.functions) {
			for statement in function.body.all_statements() {
				if let Statement::Expose { local, module } = statement
					&& !modules.contains_key(module)
				{
					modules.insert(*module, observers.exposed(id, *local, &modules));
				}
			}
		}
		observers.modules = Rc::new(modules);
		observers
	}

	/// What a value of a module stands for: its own place, or those that a reference designates.
	fn exposed(&mut self, id: FunctionId, local: LocalId, modules: &Modules) -> Vec<Spot> {
		let function = self.program.function(id);
		if !is_selection(&function.local(local).value_type) {
			return vec![Spot::of(id, local)];
		}
		let initializer = function.body.all_statements().find_map(|statement| {
			let declares =
				matches!(statement, Statement::Declare { local: declared, .. } if *declared == local);
			declares.then(|| statement.known_call()).flatten()
		});
		if let Some((initializer, _)) = initializer {
			return self.selected(initializer, modules);
		}
		let code = self.code(id);
		let names = function.body.all_statements().filter_map(|s| code.alias(s));
		let named = names.filter(|(name, _)| *name == local);
		named.map(|(_, part)| Spot { function: id, part }).collect()
	}

	/// The places of the modules before it that an initializer can select.
	fn selected(&mut self, initializer: FunctionId, modules: &Modules) -> Vec<Spot> {
		let code = self.code(initializer);
		let mut frame = Frame::new(&code, modules, Vec::new());
		let mut spots = Vec::new();
		for statement in code.function.body.all_statements() {
			frame.name(statement, &[]);
			if let Statement::Return(Some(operand)) = statement
				&& let Some(place) = operand.place()
			{
				spots.extend(frame.spots(&Part::of(place.local)));
			}
		}
		spots
	}

	fn code(&mut self, id: FunctionId) -> Rc<Code<'a>> {
		let program = self.program;
		let selections = &self.selections;
		let new = || Rc::new(Code::new(program, program.function(id), selections));
		self.codes.entry(id).or_insert_with(new).clone()
	}

	/// Notes the code of the derived values, and gives that of the `watch` blocks.
	fn declare(&mut self) -> Vec<Rc<Closure>> {
		let mut blocks = Vec::new();
		let program = self.program;
		let declares = reaching(program, |statement| statement.observation().is_some());
		// A function comes after the first one that uses it.
		let mut captured = HashMap::default();
		for (id, function) in (0..).map(FunctionId).zip(&program.functions) {
			if !declares[id.index()] {
				continue;
			}
			let code = self.code(id);
			let modules = self.modules.clone();
			let given = captured.remove(&id).unwrap_or_default();
			let mut frame = Frame::declaring(&code, &modules, id, given);
			for statement in function.body.all_statements() {
				let accesses = code.accesses(statement);
				frame.name(statement, &accesses);
				if let Statement::Declare {
					local,
					value: Some(Value::Closure(created, _)),
				} = statement
					&& let Some(closure) = frame.closure(&Operand::Place((*local).into()))
				{
					captured.insert(*created, closure.given.clone());
				}
				if let Some((called, arguments)) = statement.known_call() {
					let parameters = program.function(called).parameters();
					let given = || {
						let given = frame.given(arguments, &accesses).into_iter();
						let given = given.zip(arguments.iter().zip(parameters));
						let given = given.map(|(meaning, (argument, parameter))| {
							let place = argument.place();
							let given = place.map(|place| function.local(place.local));
							// The errors name a place as the code of the function does.
							given
								.filter(|given| written_name(given) == written_name(parameter))
								.map_or_else(Meaning::default, |_| meaning)
						});
						given.collect()
					};
					captured.entry(called).or_insert_with(given);
				}
				let Some(observation) = statement.observation() else {
					continue;
				};
				let Some(code) = frame.closure(&Operand::Place(observation.code.into())) else {
					continue;
				};
				if observation.is_derived {
					let places = observed(&frame, observation.observer);
					self.derived
						.extend(places.map(|place| (place, code.clone())));
				} else {
					blocks.push(code);
				}
			}
		}
		blocks
	}
}

/// The places that the observer belongs to.
fn observed(frame: &Frame, observer: &Place) -> impl Iterator<Item = (FunctionId, LocalId)> {
	let owners = frame.owners(observer.local);
	owners.map(|owner| (owner.function, owner.part.root))
}

/// What counts in the code that a block runs.
#[derive(Clone, Copy, PartialEq)]
struct Role {
	reads: bool,
	changes: bool,
	/// Whether the function that the code returns is a cleanup function.
	is_block: bool,
}

/// The statement of the block that causes a read or a change.
#[derive(Clone, Copy)]
struct Cause<'a> {
	function: FunctionId,
	statement: &'a Statement,
}

struct Use<'a> {
	spot: Spot,
	cause: Cause<'a>,
	/// Whether the statement gives another value to a place that exists.
	is_assigned: bool,
}

/// The code that a block still has to run.
struct Step<'a> {
	code: Rc<Closure>,
	role: Role,
	/// None in the block itself: each of its statements is a cause.
	cause: Option<Cause<'a>>,
}

/// All that one run of a block can do.
struct Run<'c, 'a> {
	observers: &'c mut Observers<'a>,
	reads: Vec<Use<'a>>,
	changes: Vec<Use<'a>>,
	pending: VecDeque<Step<'a>>,
	entered: HashMap<FunctionId, Vec<(Role, Rc<Closure>)>>,
}

impl<'c, 'a> Run<'c, 'a> {
	fn new(observers: &'c mut Observers<'a>, block: Rc<Closure>) -> Self {
		let role = Role {
			reads: true,
			changes: true,
			is_block: true,
		};
		let block = Step {
			code: block,
			role,
			cause: None,
		};
		let mut run = Self {
			observers,
			reads: Vec::new(),
			changes: Vec::new(),
			pending: VecDeque::from([block]),
			entered: HashMap::default(),
		};
		while let Some(step) = run.pending.pop_front() {
			let function = step.code.function;
			if step.code.is_alone() && !run.observers.names_module[function.index()]
				|| run.observers.program.function(function).file == INSTANCES
			{
				continue;
			}
			let entries = run.entered.entry(step.code.function).or_default();
			let entry = (step.role, step.code.clone());
			if entries.len() < ENTRIES && !entries.contains(&entry) {
				entries.push(entry);
				run.step(step);
			}
		}
		run
	}

	fn step(&mut self, step: Step<'a>) {
		let role = step.role;
		let function = step.code.function;
		let code = self.observers.code(function);
		let modules = self.observers.modules.clone();
		let mut frame = Frame::new(&code, &modules, step.code.given.clone());
		for statement in code.function.body.all_statements() {
			let cause = step.cause.unwrap_or(Cause {
				function,
				statement,
			});
			let accesses = code.accesses(statement);
			frame.name(statement, &accesses);
			for access in &accesses {
				let (uses, part) = match access {
					Access::Read(part) | Access::ReadFromEnd(part, _) if role.reads => {
						(&mut self.reads, part)
					}
					Access::Store(part) if role.changes => (&mut self.changes, part),
					_ => continue,
				};
				let is_assigned = matches!(statement, Statement::Assign { .. });
				let program = self.observers.program;
				let spots = frame.spots(part).filter(|spot| is_followed(program, spot));
				uses.extend(spots.map(|spot| Use {
					spot,
					cause,
					is_assigned,
				}));
			}
			if let Statement::Return(Some(operand)) = statement
				&& role.is_block
				&& let Some(code) = frame.closure(operand)
			{
				let role = Role {
					reads: false,
					is_block: false,
					..role
				};
				let cause = step.cause;
				self.pending.push_back(Step { code, role, cause });
			}
			if let Some(call) = statement.call()
				&& let Some((code, role)) = self.called(&frame, call, &accesses, role)
			{
				// The source of a block inside this one is there too.
				let cause = if role.is_block {
					step.cause
				} else {
					Some(cause)
				};
				self.pending.push_back(Step { code, role, cause });
			}
		}
	}

	/// The code that a call runs, with what counts in it.
	fn called(
		&self,
		frame: &Frame,
		call: &Call,
		accesses: &[Access],
		role: Role,
	) -> Option<(Rc<Closure>, Role)> {
		let role = Role {
			is_block: false,
			..role
		};
		let derived = Role {
			changes: false,
			..role
		};
		let given = || frame.given(&call.arguments, accesses);
		match call.callee {
			Callee::Function(function) => {
				let given = given();
				Some((Rc::new(Closure { function, given }), role))
			}
			Callee::Indirect(local) => {
				let closure = frame.closure(&Operand::Place(local.into()))?;
				let function = closure.function;
				let given = [closure.given.clone(), given()].concat();
				Some((Rc::new(Closure { function, given }), role))
			}
			Callee::Builtin(Builtin::ObserverRefresh) => {
				let mut places = observed(frame, call.arguments[0].place()?);
				let code = places.find_map(|place| self.observers.derived.get(&place))?;
				Some((code.clone(), derived))
			}
			Callee::Builtin(Builtin::ObserverDerive) => {
				Some((frame.closure(&call.arguments[1])?, derived))
			}
			// Another block that the run declares reads for itself.
			Callee::Builtin(Builtin::ObserverWatch) => {
				let role = Role {
					reads: false,
					is_block: true,
					..role
				};
				Some((frame.closure(&call.arguments[1])?, role))
			}
			Callee::Builtin(_) => None,
		}
	}

	/// The changes that would run the block again, each with a read.
	fn conflicts(&self) -> impl Iterator<Item = (&Use<'a>, &Use<'a>)> {
		self.changes.iter().filter_map(|change| {
			let read = self.reads.iter().find(|read| change.reaches(read));
			Some((change, read?))
		})
	}
}

impl Use<'_> {
	/// Whether this change is one of what the other use reads.
	fn reaches(&self, read: &Self) -> bool {
		let (change, read) = (&self.spot, &read.spot);
		let (new, old) = (&change.part.steps, &read.part.steps);
		if (change.function, change.part.root) != (read.function, read.part.root)
			|| !new.iter().zip(old).all(|(new, old)| can_be_same(new, old))
		{
			return false;
		}
		// Another item at the same index does not change whether there is one.
		let is_test = matches!(old[..], [.., SourceStep::Item(_), SourceStep::Present]);
		if self.is_assigned && is_test && (!change.part.is_exact || new.len() + 1 == old.len()) {
			return false;
		}
		// What a function finds in a collection is not its length.
		let is_length = |larger: &Part, smaller: &Part| {
			!larger.is_exact && smaller.steps.get(larger.steps.len()) == Some(&SourceStep::Length)
		};
		!is_length(&change.part, &read.part) && !is_length(&read.part, &change.part)
	}
}

fn can_be_same(first: &SourceStep, second: &SourceStep) -> bool {
	match (first, second) {
		(
			SourceStep::Item(Operand::Constant(first)),
			SourceStep::Item(Operand::Constant(second)),
		) => first == second,
		(SourceStep::Item(_), SourceStep::Item(_)) => true,
		_ => first == second,
	}
}

/// Whether an observer runs again after a change of the part.
fn is_followed(program: &Program, spot: &Spot) -> bool {
	let function = program.function(spot.function);
	let local = function.local(spot.part.root);
	// A parameter behaves as a `state` value during the call.
	let is_parameter =
		spot.part.root.index() < function.parameter_count && local.ownership == Ownership::Mutable;
	local.is_state || is_parameter || spot.part.reach != Reach::Beside
}

/// The name of what the two uses have in common, as far as fields lead to it.
fn name(program: &Program, change: &Spot, read: &Spot) -> String {
	let common = match change.part.steps.len() > read.part.steps.len() {
		true => change,
		false => read,
	};
	let local = program.function(common.function).local(common.part.root);
	if local.is_temporary() {
		return "a value".to_owned();
	}
	let mut name = format!("`{}", written_name(local));
	for step in &common.part.steps {
		match step {
			SourceStep::Field(field) if !field.starts_with('#') => {
				name.push_str(&format!(".{field}"));
			}
			_ => break,
		}
	}
	name + "`"
}
