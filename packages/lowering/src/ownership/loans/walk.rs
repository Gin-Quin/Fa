//! Follows the tasks of a function through its statements.

use std::collections::BTreeMap;

use fa_ir::{
	Builtin, Call, Callee, FunctionId, LocalId, Operand, Ownership, Place, Start, Statement, Type,
	Value,
};

use super::super::flow::Point;
use super::super::{places, value};
use super::code::{Closure, Code, Root, Spot, is_scalar, tasks};
use super::{Holder, Loan, Loans, Problem, Refusal, Summary};

type State = BTreeMap<Holder, Loans>;

/// Where the loans of a task go.
#[derive(Clone, Copy, PartialEq)]
enum Destination {
	Holder(Holder),
	Result,
}

pub(super) struct Walk<'a, 'ir> {
	code: &'a Code<'ir>,
	summaries: &'a [Summary],
	summary: Summary,
	refusals: Vec<Refusal>,
}

impl<'a, 'ir> Walk<'a, 'ir> {
	/// What the function does with tasks, and its errors.
	pub fn run(code: &'a Code<'ir>, summaries: &'a [Summary]) -> (Summary, Vec<Refusal>) {
		let mut walk = Self {
			code,
			summaries,
			summary: Summary::default(),
			refusals: Vec::new(),
		};
		walk.changes();
		if !code.has_tasks() && !walk.receives_tasks() {
			return (walk.summary, Vec::new());
		}
		let states = walk.states();
		walk.refusals.clear();
		for (point, state) in states.into_iter().enumerate() {
			if let Some(state) = state {
				walk.step(point, state);
			}
		}
		(walk.summary, walk.refusals)
	}

	/// The values of the modules that the function changes, before any task that it starts and
	/// forgets.
	fn changes(&mut self) {
		for statement in &self.code.flow.steps {
			if !matches!(statement, Statement::Start(_)) {
				for (spot, changes, _) in self.accesses(statement) {
					if changes && matches!(spot.root, Root::Module(_)) {
						self.summary.changes.insert(spot);
					}
				}
			}
		}
	}

	/// Whether a callee can leave a task in a value of a module.
	fn receives_tasks(&self) -> bool {
		self.code.function.references().any(|reference| {
			matches!(reference, fa_ir::Reference::Function(id)
				if !self.summaries[id.index()].kept.is_empty())
		})
	}

	/// The tasks that exist before each statement that can run.
	fn states(&mut self) -> Vec<Option<State>> {
		let code = self.code;
		let mut states: Vec<Option<State>> = vec![None; code.flow.steps.len()];
		let parameters = code.function.parameters().iter().zip(0..);
		let parameters = parameters.filter(|(parameter, _)| tasks(&parameter.value_type) > 0);
		let held = parameters.map(|(_, position)| {
			let local = LocalId(position);
			let loans = Loans::from([(Loan::Held(local), 0)]);
			(Some(Root::Local(local)), loans)
		});
		let Some(first) = code.flow.first else {
			return states;
		};
		states[first] = Some(held.collect());
		let mut pending = std::collections::BTreeSet::from([first]);
		while let Some(point) = pending.pop_first() {
			let state = states[point].clone().expect("a reached statement");
			let [success, failure] = self.step(point, state);
			let edges = code.flow.edges[point];
			for (next, state) in [(edges.success, success), (edges.other, failure)] {
				if let Some(next) = next
					&& self.join(next, &mut states[next], state)
				{
					pending.insert(next);
				}
			}
		}
		states
	}

	/// Adds the tasks that reach a statement. A local that its block drops holds none.
	fn join(&self, point: Point, known: &mut Option<State>, state: State) -> bool {
		let mut is_new = known.is_none();
		let known = known.get_or_insert_default();
		for (holder, loans) in state {
			if let Some(Root::Local(local)) = holder
				&& !self.code.exists_at(local, point)
			{
				continue;
			}
			let kept = known.entry(holder).or_default();
			for (loan, began) in loans {
				kept.entry(loan).or_insert_with(|| {
					is_new = true;
					began
				});
			}
		}
		is_new
	}

	/// The tasks after the statement when it succeeds, then when it fails.
	fn step(&mut self, here: Point, mut state: State) -> [State; 2] {
		let statement = self.code.flow.steps[here];
		self.conflicts(here, statement, &state);
		let loans = if let Some(start) = statement.start() {
			let is_detached = matches!(statement, Statement::Start(_));
			self.start(here, start, is_detached, &mut state)
		} else if let Some(call) = statement.call() {
			self.call(here, call, &mut state)
		} else {
			let mut loans = Loans::new();
			for input in statement.inputs() {
				loans.extend(self.held(input, &state));
			}
			loans
		};
		for input in statement.inputs() {
			if let Operand::Move(place) = input {
				self.release(place, &mut state);
			}
		}
		let failure = state.clone();
		match statement {
			Statement::Declare { local, .. } if self.code.is_owner(*local) => {
				let holder = Some(Root::Local(*local));
				state.remove(&holder);
				if tasks(&self.code.function.local(*local).value_type) > 0 {
					self.keep(here, Destination::Holder(holder), loans, &mut state);
				}
			}
			Statement::Assign { place, .. } => {
				self.release(place, &mut state);
				if self.place_tasks(place) > 0 {
					let holder = Destination::Holder(Some(self.code.spot(place).root));
					self.keep(here, holder, loans, &mut state);
				}
			}
			Statement::Return(Some(_)) if tasks(&self.code.function.result) > 0 => {
				self.keep(here, Destination::Result, loans, &mut state);
			}
			Statement::Throw(_) => {
				self.keep(here, Destination::Holder(None), loans, &mut state);
			}
			Statement::Drop { local, .. } => {
				state.remove(&Some(Root::Local(*local)));
			}
			Statement::Finalize { place, .. } => self.release(place, &mut state),
			_ => {}
		}
		[state, failure]
	}

	fn place_tasks(&self, place: &Place) -> usize {
		place.value_type(self.code.function).map_or(0, tasks)
	}

	/// The tasks of the place end or leave it. Another one can stay in the same owner.
	fn release(&self, place: &Place, state: &mut State) {
		let spot = self.code.spot(place);
		if self.place_tasks(place) > 0
			&& (spot.is_whole() || tasks(self.code.root_type(spot.root)) == 1)
		{
			state.remove(&Some(spot.root));
		}
	}

	/// The loans of the tasks that the operand gives or lends.
	fn held(&self, operand: &Operand, state: &State) -> Loans {
		match operand.place() {
			Some(place) if self.place_tasks(place) > 0 => {
				let holder = Some(self.code.spot(place).root);
				state.get(&holder).cloned().unwrap_or_default()
			}
			_ => Loans::new(),
		}
	}

	/// Leaves tasks with these loans in the destination.
	fn keep(&mut self, here: Point, destination: Destination, loans: Loans, state: &mut State) {
		for (loan, began) in loans {
			if let Loan::Place {
				spot,
				changes,
				by_name: false,
			} = &loan
				&& self.can_end_before(spot.root, destination)
			{
				self.refusals.push(Refusal {
					problem: Problem::Outlived,
					point: here,
					input: None,
					spot: Some(spot.clone()),
					changes: *changes,
					began,
				});
				continue;
			}
			let holder = match destination {
				Destination::Result => {
					self.summary.result.insert(loan);
					continue;
				}
				Destination::Holder(holder) => holder,
			};
			let is_seen = match holder {
				Some(Root::Local(local)) => self.code.is_lent(local),
				Some(Root::Module(_)) | None => true,
			};
			if is_seen {
				let kept = self.summary.kept.entry(holder).or_default();
				kept.insert(loan.clone());
			}
			let kept = state.entry(holder).or_default();
			kept.entry(loan).or_insert(began);
		}
	}

	fn can_end_before(&self, used: Root, destination: Destination) -> bool {
		let Root::Local(used) = used else {
			return false;
		};
		match destination {
			Destination::Result => !self.code.is_lent(used),
			Destination::Holder(Some(Root::Local(holder))) if !self.code.is_lent(holder) => {
				!self.code.outlives(used, holder)
			}
			Destination::Holder(Some(Root::Local(_))) => !self.code.is_lent(used),
			Destination::Holder(_) => true,
		}
	}

	/// The task uses the place of the operand, with the tasks inside it.
	fn lend(&self, here: Point, operand: &Operand, changes: bool, state: &State) -> Loans {
		let mut loans = self.held(operand, state);
		let places = lent(operand).into_iter().map(|place| Loan::Place {
			spot: self.code.spot(place),
			changes,
			by_name: false,
		});
		loans.extend(places.map(|loan| (loan, here)));
		loans
	}

	/// The task can call the function: it uses the places that the function captured.
	fn lend_closure(
		&mut self,
		here: Point,
		(local, (id, captures)): (LocalId, Closure<'ir>),
		state: &State,
	) -> Loans {
		let mut loans = Loans::new();
		let parameters = self.code.program.function(id).parameters();
		for (capture, parameter) in captures.iter().zip(parameters) {
			if let Operand::Borrow(place) = capture {
				let changes = parameter.ownership == Ownership::Mutable;
				match self.code.closure(place) {
					Some(inner) => loans.extend(self.lend_closure(here, inner, state)),
					None => loans.extend(self.lend(here, capture, changes, state)),
				}
			}
		}
		if !captures.is_empty() {
			let operand = Operand::Place(local.into());
			loans.extend(self.lend(here, &operand, false, state));
		}
		let captures: Vec<_> = captures.iter().collect();
		let summaries = self.summaries;
		for loan in &summaries[id.index()].result {
			let given = self.translate(here, loan, id, &captures, state);
			loans.extend(given.unwrap_or_default());
		}
		loans
	}

	/// A loan of a callee in the places of its caller. `None` for one of an unknown argument.
	fn translate(
		&mut self,
		here: Point,
		loan: &Loan,
		callee: FunctionId,
		arguments: &[&Operand],
		state: &State,
	) -> Option<Loans> {
		let (spot, changes, by_name) = match loan {
			Loan::Held(parameter) => {
				let argument = arguments.get(parameter.index())?;
				return Some(self.held(argument, state));
			}
			Loan::Place {
				spot,
				changes,
				by_name,
			} => (spot, *changes, *by_name),
		};
		let Root::Local(parameter) = spot.root else {
			let mut spot = spot.clone();
			spot.root = self.code.root(spot.root);
			let loan = Loan::Place {
				spot,
				changes,
				by_name,
			};
			return Some(Loans::from([(loan, here)]));
		};
		let argument = *arguments.get(parameter.index())?;
		if let Some(closure) = argument.place().and_then(|place| self.code.closure(place)) {
			return Some(self.lend_closure(here, closure, state));
		}
		let expected = &self
			.code
			.program
			.function(callee)
			.local(parameter)
			.value_type;
		let places = lent(argument).into_iter().map(|place| {
			let is_same = place.value_type(self.code.function) == Some(expected);
			let loan = Loan::Place {
				spot: self.code.spot(place).join(&spot.path, is_same),
				changes,
				by_name: false,
			};
			(loan, here)
		});
		Some(places.collect())
	}

	fn start(&mut self, here: Point, start: &Start, is_detached: bool, state: &mut State) -> Loans {
		let arguments: Vec<_> = start.arguments.iter().collect();
		let mut loans = self.known_call(here, start.function, &arguments, state);
		let parameters = self.code.program.function(start.function).parameters();
		for (&argument, parameter) in arguments.iter().zip(parameters) {
			if let Some(closure) = argument.place().and_then(|place| self.code.closure(place)) {
				loans.extend(self.lend_closure(here, closure, state));
				continue;
			}
			loans.extend(match parameter.ownership {
				Ownership::Owned => self.held(argument, state),
				Ownership::Mutable => self.lend(here, argument, true, state),
				_ if is_scalar(&parameter.value_type) => Loans::new(),
				_ => self.lend(here, argument, false, state),
			});
		}
		if is_detached {
			self.detach(here, loans);
			return Loans::new();
		}
		for spot in self.callee_changes(Callee::Function(start.function), &arguments) {
			let loan = Loan::Place {
				spot,
				changes: true,
				by_name: true,
			};
			loans.insert(loan, here);
		}
		// This task is now the one to wait for.
		loans.values_mut().for_each(|began| *began = here);
		loans
	}

	/// A task without a handle only uses what it owns and the values of the modules.
	fn detach(&mut self, here: Point, loans: Loans) {
		for (loan, began) in loans {
			match loan {
				Loan::Held(_) => {
					self.summary.kept.entry(None).or_default().insert(loan);
				}
				Loan::Place { spot, changes, .. } if matches!(spot.root, Root::Local(_)) => {
					self.refusals.push(Refusal {
						problem: Problem::Detached,
						point: here,
						input: None,
						spot: Some(spot),
						changes,
						began,
					});
				}
				Loan::Place { .. } => {}
			}
		}
	}

	/// The loans of the tasks that the call gives.
	fn call(&mut self, here: Point, call: &Call, state: &mut State) -> Loans {
		let arguments: Vec<_> = call.arguments.iter().collect();
		match call.callee {
			Callee::Function(id) => self.known_call(here, id, &arguments, state),
			Callee::Indirect(local) => match self.code.closure(&local.into()) {
				Some((_, (id, captures))) => {
					let arguments: Vec<_> = captures.iter().chain(arguments).collect();
					self.known_call(here, id, &arguments, state)
				}
				None => self.unknown_call(here, local, &arguments, state),
			},
			Callee::Builtin(builtin) => self.builtin(here, builtin, call, state),
		}
	}

	fn builtin(&mut self, here: Point, builtin: Builtin, call: &Call, state: &mut State) -> Loans {
		let receiver = call.arguments.first().and_then(Operand::place);
		let Some(receiver) = receiver else {
			return Loans::new();
		};
		if let Some(change) = call.array_change() {
			if let Some(item) = change.value {
				let holder = Destination::Holder(Some(self.code.spot(receiver).root));
				let loans = self.held(item, state);
				self.keep(here, holder, loans, state);
				return Loans::new();
			}
			return self.held(&call.arguments[0], state);
		}
		let gives_task = matches!(
			receiver.value_type(self.code.function).map(Type::unfold),
			Some(Type::Task(task)) if tasks(&task.result) > 0
		);
		match builtin {
			// The task that it gives still uses what the first one was given.
			Builtin::TaskWait if gives_task => Loans::new(),
			Builtin::TaskWait | Builtin::TaskCancel => {
				self.release(receiver, state);
				Loans::new()
			}
			Builtin::TaskResult if gives_task => {
				let loans = self.held(&call.arguments[0], state);
				self.release(receiver, state);
				loans
			}
			_ => Loans::new(),
		}
	}

	fn known_call(
		&mut self,
		here: Point,
		id: FunctionId,
		arguments: &[&Operand],
		state: &mut State,
	) -> Loans {
		self.kept(here, id, arguments, state);
		for argument in arguments {
			self.callback(here, argument, state);
		}
		let mut loans = Loans::new();
		let summaries = self.summaries;
		for loan in &summaries[id.index()].result {
			let given = self.translate(here, loan, id, arguments, state);
			loans.extend(given.unwrap_or_default());
		}
		loans
	}

	/// A function given to a call can run during it.
	fn callback(&mut self, here: Point, argument: &Operand, state: &mut State) {
		if let Some((_, (id, captures))) = argument.place().and_then(|p| self.code.closure(p)) {
			let captures: Vec<_> = captures.iter().collect();
			self.kept(here, id, &captures, state);
			for capture in captures {
				self.callback(here, capture, state);
			}
		}
	}

	/// Adds the tasks that the callee leaves somewhere.
	fn kept(&mut self, here: Point, id: FunctionId, arguments: &[&Operand], state: &mut State) {
		let summaries = self.summaries;
		for (holder, loans) in &summaries[id.index()].kept {
			let holder = match holder {
				Some(Root::Local(parameter)) => {
					let argument = arguments.get(parameter.index());
					let place = argument.and_then(|argument| argument.place());
					place.map(|place| self.code.spot(place).root)
				}
				_ => holder.map(|root| self.code.root(root)),
			};
			for loan in loans {
				match self.translate(here, loan, id, arguments, state) {
					Some(loans) => self.keep(here, Destination::Holder(holder), loans, state),
					None => self.refusals.push(Refusal {
						problem: Problem::Outlived,
						point: here,
						input: None,
						spot: None,
						changes: false,
						began: here,
					}),
				}
			}
		}
	}

	/// A function that the code does not know can give each argument to the task of its result,
	/// and keep each task that it receives.
	fn unknown_call(
		&mut self,
		here: Point,
		function: LocalId,
		arguments: &[&Operand],
		state: &mut State,
	) -> Loans {
		let parameters = &self.code.function.signature(function).parameters;
		let mut loans = self.lend(here, &Operand::Place(function.into()), false, state);
		for (&argument, parameter) in arguments.iter().zip(parameters) {
			if parameter.ownership == Ownership::Owned {
				let given = self.held(argument, state);
				self.keep(here, Destination::Holder(None), given, state);
			} else if let Some(closure) = argument.place().and_then(|p| self.code.closure(p)) {
				loans.extend(self.lend_closure(here, closure, state));
			} else {
				let changes = parameter.ownership == Ownership::Mutable;
				if changes || !is_scalar(&parameter.value_type) {
					loans.extend(self.lend(here, argument, changes, state));
				}
			}
			self.callback(here, argument, state);
		}
		for (&argument, parameter) in arguments.iter().zip(parameters) {
			if parameter.ownership == Ownership::Mutable
				&& let Some(place) = argument.place()
				&& self.place_tasks(place) > 0
			{
				let holder = Destination::Holder(Some(self.code.spot(place).root));
				self.keep(here, holder, loans.clone(), state);
			}
		}
		loans
	}

	/// The uses that a pending task forbids.
	fn conflicts(&mut self, here: Point, statement: &Statement, state: &State) {
		if state.is_empty() {
			return;
		}
		let accesses = self.accesses(statement);
		for (loan, &began) in state.values().flatten() {
			let Loan::Place { spot, changes, .. } = loan else {
				continue;
			};
			let conflict = accesses
				.iter()
				.find(|(used, is_change, _)| (*changes || *is_change) && used.overlaps(spot));
			if let Some((_, _, input)) = conflict {
				self.refusals.push(Refusal {
					problem: Problem::Used,
					point: here,
					input: *input,
					spot: Some(spot.clone()),
					changes: *changes,
					began,
				});
			}
		}
	}

	/// The places that the statement uses, whether it changes them, and the input that names each
	/// one. A new name for a place does not use it.
	fn accesses(&self, statement: &Statement) -> Vec<(Spot, bool, Option<usize>)> {
		let code = self.code;
		let mut found = Vec::new();
		let mut add = |place: &Place, changes, input| {
			found.push((code.spot(place), changes, input));
			for index in place.indices().filter_map(Operand::place) {
				found.push((code.spot(index), false, input));
			}
		};
		match statement {
			Statement::Defer { .. } | Statement::Drop { .. } | Statement::Finalize { .. } => {
				return found;
			}
			Statement::Declare { local, .. }
				if code.function.local(*local).ownership == Ownership::View =>
			{
				return found;
			}
			Statement::Assign { place, .. } => add(place, true, None),
			_ => {}
		}
		for place in places::reads(statement)
			.into_iter()
			.filter_map(Operand::place)
		{
			add(place, false, None);
		}
		let is_closure = matches!(value(statement), Some(Value::Closure(..)));
		let is_call = statement.start().is_some() || statement.call().is_some();
		for (position, input) in statement.inputs().iter().enumerate() {
			match input {
				Operand::Gather(parts) => {
					parts
						.iter()
						.for_each(|part| add(&part.place, false, Some(position)));
				}
				Operand::Borrow(_) if is_closure => {}
				Operand::Move(place) => add(place, true, Some(position)),
				_ => {
					let changes = is_call && code.mode(statement, position) == Ownership::Mutable;
					if let Some(place) = input.place() {
						add(place, changes, Some(position));
					}
				}
			}
		}
		if is_call {
			let arguments: Vec<_> = statement.inputs().iter().collect();
			for (position, argument) in arguments.iter().enumerate() {
				self.captured(argument.place(), Some(position), &mut found);
			}
			let callee = match (statement.start(), statement.call()) {
				(Some(start), _) => Callee::Function(start.function),
				(None, Some(call)) => call.callee,
				(None, None) => return found,
			};
			if let Callee::Indirect(local) = callee {
				self.captured(Some(&local.into()), None, &mut found);
			}
			let changes = self.callee_changes(callee, &arguments).into_iter();
			found.extend(changes.map(|spot| (spot, true, None)));
		}
		found
	}

	/// The places that a function given to a call captured.
	fn captured(
		&self,
		function: Option<&Place>,
		input: Option<usize>,
		found: &mut Vec<(Spot, bool, Option<usize>)>,
	) {
		let Some((_, (id, captures))) = function.and_then(|place| self.code.closure(place)) else {
			return;
		};
		let parameters = self.code.program.function(id).parameters();
		for (capture, parameter) in captures.iter().zip(parameters) {
			if let Operand::Borrow(place) = capture {
				let changes = parameter.ownership == Ownership::Mutable;
				found.push((self.code.spot(place), changes, input));
				self.captured(Some(place), input, found);
			}
		}
	}

	/// The values of the modules that a call changes, itself or through a function given to it.
	fn callee_changes(&self, callee: Callee, arguments: &[&Operand]) -> Vec<Spot> {
		let mut functions = Vec::new();
		let mut pending = Vec::new();
		match callee {
			Callee::Function(id) => functions.push(id),
			Callee::Indirect(local) => pending.push(local.into()),
			Callee::Builtin(_) => return Vec::new(),
		}
		pending.extend(
			arguments
				.iter()
				.filter_map(|argument| argument.place().cloned()),
		);
		while let Some(place) = pending.pop() {
			if let Some((_, (id, captures))) = self.code.closure(&place) {
				functions.push(id);
				pending.extend(captures.iter().filter_map(Operand::place).cloned());
			}
		}
		let changes = functions
			.iter()
			.flat_map(|id| &self.summaries[id.index()].changes);
		let changes = changes.map(|spot| {
			let mut spot = spot.clone();
			spot.root = self.code.root(spot.root);
			spot
		});
		changes.collect()
	}
}

/// The places that a call can lend through the operand.
fn lent(operand: &Operand) -> Vec<&Place> {
	match operand {
		Operand::Gather(parts) => parts.iter().map(|part| &part.place).collect(),
		Operand::Constant(_) | Operand::Copy(_) => Vec::new(),
		_ => operand.place().into_iter().collect(),
	}
}
