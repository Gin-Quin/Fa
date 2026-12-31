//! Follows the tasks and the observers of a function through its statements.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use fa_ir::{FunctionId, LocalId, ModuleId, Operand, Place, Reference, Statement, Value};

use super::super::{flow::Point, notes::Site, value};
use super::code::{Closure, Code, Root, Spot, handles};
use super::derived::Derivations;
use super::uses::Act;
use super::{Access, Holder, Loan, Loans, Problem, Refusal, Summary};

/// The loans of the handles that each owner can hold. The statements that change none share it, and
/// the others share the loans of the owners that they leave alone.
pub(super) type State = Rc<BTreeMap<Holder, Rc<Loans>>>;

/// Where the loans of a handle go.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Destination {
	Holder(Holder),
	Result,
}

pub(super) struct Walk<'a, 'ir> {
	pub code: &'a Code<'ir>,
	pub known: Known<'a, 'ir>,
	/// The source of each statement, when this build read it.
	pub sites: Option<&'a [Site]>,
	pub summary: Summary,
	pub refusals: Vec<Refusal>,
	/// The places that the function changes, and where.
	changes: Vec<(Spot, Point)>,
	/// What the walk asked about other functions than its callees.
	pub asked: RefCell<Asked>,
}

/// What every walk knows of the program.
#[derive(Clone, Copy)]
pub(super) struct Known<'a, 'ir> {
	pub codes: &'a [Code<'ir>],
	/// The functions used as values.
	pub values: &'a [FunctionId],
	pub derivations: &'a Derivations,
	pub summaries: &'a [Summary],
	/// The values of the modules that some function changes.
	pub changed: &'a BTreeSet<ModuleId>,
}

/// A change of these answers walks the function again.
#[derive(Default)]
pub(super) struct Asked {
	/// The functions that a call through a value could run.
	pub functions: BTreeSet<FunctionId>,
	/// Whether some function changes the value of a module.
	pub changes: bool,
}

impl<'a, 'ir> Walk<'a, 'ir> {
	/// What the function does with handles, and its errors.
	pub fn run(
		known: Known<'a, 'ir>,
		sites: Option<&'a [Site]>,
		function: usize,
	) -> (Summary, Vec<Refusal>, Asked) {
		let mut walk = Self {
			code: &known.codes[function],
			known,
			sites,
			summary: Summary::default(),
			refusals: Vec::new(),
			changes: Vec::new(),
			asked: RefCell::default(),
		};
		walk.find_changes();
		walk.find_reads();
		walk.started_callbacks();
		walk.check_rounds();
		if !walk.code.has_handles() && !walk.receives_handles() {
			return walk.end();
		}
		let refused = std::mem::take(&mut walk.refusals);
		let states = walk.states();
		walk.refusals = refused;
		for (point, state) in states.into_iter().enumerate() {
			if let Some(state) = state {
				walk.step(point, state);
			}
		}
		walk.removed_places();
		walk.end()
	}

	fn end(self) -> (Summary, Vec<Refusal>, Asked) {
		(self.summary, self.refusals, self.asked.into_inner())
	}

	/// The places that the function changes, before any task that it starts and forgets. The callers
	/// see those that are not its own.
	fn find_changes(&mut self) {
		for (point, statement) in self.code.flow.steps.iter().enumerate() {
			if matches!(statement, Statement::Start(_)) {
				continue;
			}
			for (spot, act, input) in self.accesses(statement) {
				if act == Act::Read {
					continue;
				}
				let is_module = self.code.module(spot.root).is_some();
				// A function that names the value itself reports its own calls.
				if is_module && act == Act::ChangeCopy && input.is_some() {
					self.refusals.push(Refusal {
						problem: Problem::Unseen,
						point,
						input,
						spot: Some(spot.clone()),
						access: Access::Change,
						began: point,
					});
				}
				if is_module || self.code.is_changeable(spot.root) {
					self.summary.changes.insert(spot.clone().seen_outside());
					if act == Act::ChangeCopy {
						self.summary.copies.insert(spot.clone().seen_outside());
					}
				}
				self.changes.push((spot, point));
			}
			for handler in self.handlers(statement) {
				let mut handled = self.handled(handler);
				handled.retain(|spot| self.code.is_changeable(spot.root));
				self.summary.changes.extend(handled);
			}
		}
	}

	fn find_reads(&mut self) {
		for reference in self.code.function.references() {
			match reference {
				Reference::Module(module) => {
					let reads = self.module_reads(module);
					self.summary.reads.extend(reads);
				}
				Reference::Function(id) => {
					let reads = &self.known.summaries[id.index()].reads;
					self.summary.reads.extend(reads);
				}
			}
		}
	}

	/// The value of a module, then those that it is computed from.
	pub fn module_reads(&self, module: ModuleId) -> impl Iterator<Item = ModuleId> + use<'a> {
		let summaries = self.known.summaries;
		let compute = self.known.derivations.get(&module);
		let reads = compute.map(|&compute| summaries[compute].reads.iter().copied());
		std::iter::once(module).chain(reads.into_iter().flatten())
	}

	/// Keeps the refusals about a part that a change of this function takes away. Those about a
	/// part of a module value wait for the changes of the other functions. The callers don't repeat
	/// an error of this function.
	fn removed_places(&mut self) {
		let (code, changes) = (self.code, &self.changes);
		let mut removed = Vec::new();
		self.refusals.retain_mut(|refusal| {
			let Some(part) = refusal
				.spot
				.as_ref()
				.filter(|_| refusal.problem == Problem::Removed)
			else {
				return true;
			};
			let mut changes = changes.iter();
			let removes =
				|change: &&(Spot, Point)| change.0.root == part.root && change.0.removes(part);
			let change = changes.find(removes);
			refusal.point = change.map_or(refusal.began, |&(_, point)| point);
			if change.is_some() {
				removed.push(Loan::given(part.clone(), Access::Follow));
			}
			change.is_some() || code.module(part.root).is_some()
		});
		self.summary.result.retain(|loan| !removed.contains(loan));
		for loans in self.summary.kept.values_mut() {
			loans.retain(|loan| !removed.contains(loan));
		}
	}

	/// Whether a callee can leave a handle in a value of a module.
	fn receives_handles(&self) -> bool {
		self.code.function.references().any(|reference| {
			matches!(reference, Reference::Function(id)
				if !self.known.summaries[id.index()].kept.is_empty())
		})
	}

	/// The handles that exist before each statement that can run.
	fn states(&mut self) -> Vec<Option<State>> {
		let code = self.code;
		let mut states: Vec<Option<State>> = vec![None; code.flow.steps.len()];
		let parameters = code.function.parameters().iter().zip(0..);
		let parameters = parameters.filter(|(parameter, _)| handles(&parameter.value_type) > 0);
		let mut held = BTreeMap::new();
		for (_, position) in parameters {
			let local = LocalId(position);
			let holder = Some(code.spot(&local.into()).root);
			let loans: &mut Rc<Loans> = held.entry(holder).or_default();
			Rc::make_mut(loans).insert(Loan::Held(local), 0);
		}
		let Some(first) = code.flow.first else {
			return states;
		};
		states[first] = Some(Rc::new(held));
		let mut pending = BTreeSet::from([first]);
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

	/// Adds the handles that reach a statement. A local that its block drops holds none.
	fn join(&self, point: Point, known: &mut Option<State>, mut state: State) -> bool {
		let exists = |holder: &Holder| match holder {
			Some(Root::Local(local)) => self.code.exists_at(*local, point),
			_ => true,
		};
		if !state.keys().all(exists) {
			Rc::make_mut(&mut state).retain(|holder, _| exists(holder));
		}
		let Some(known) = known else {
			*known = Some(state);
			return true;
		};
		if Rc::ptr_eq(known, &state) {
			return false;
		}
		let mut is_new = false;
		for (holder, loans) in state.iter() {
			for (loan, &began) in loans.iter() {
				if known
					.get(holder)
					.is_none_or(|loans| !loans.contains_key(loan))
				{
					let kept = Rc::make_mut(known).entry(*holder).or_default();
					Rc::make_mut(kept).insert(loan.clone(), began);
					is_new = true;
				}
			}
		}
		is_new
	}

	/// The handles after the statement when it succeeds, then when it fails.
	fn step(&mut self, here: Point, mut state: State) -> [State; 2] {
		let statement = self.code.flow.steps[here];
		self.conflicts(here, statement, &state);
		if let Some(Value::Closure(id, captures)) = value(statement) {
			self.follows_itself(here, *id, captures.len());
		}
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
			for handler in self.handlers(statement) {
				self.handle_events(here, handler, &mut state);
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
				remove(&mut state, &holder);
				if handles(&self.code.function.local(*local).value_type) > 0 {
					self.keep(here, Destination::Holder(holder), loans, &mut state);
				}
			}
			Statement::Assign { place, .. } => {
				self.release(place, &mut state);
				if self.place_handles(place) > 0 {
					let holder = Destination::Holder(Some(self.code.spot(place).root));
					self.keep(here, holder, loans, &mut state);
				}
			}
			Statement::Return(Some(_)) if handles(&self.code.function.result) > 0 => {
				self.keep(here, Destination::Result, loans, &mut state);
			}
			Statement::Throw(_) => {
				self.keep(here, Destination::Holder(None), loans, &mut state);
			}
			Statement::Drop { local, .. } => {
				remove(&mut state, &Some(Root::Local(*local)));
			}
			Statement::Finalize { place, .. } => self.release(place, &mut state),
			_ => {}
		}
		[state, failure]
	}

	/// The function runs at any wait from now on, as the blocks do. What it leaves in a module only
	/// uses the values of the modules, which the tasks read by their names.
	fn handle_events(&mut self, here: Point, handler: Closure, state: &mut State) {
		let mut after = state.clone();
		self.runs(here, handler, &mut after);
		let is_own = |holder: &Holder| holder.is_some_and(|root| self.code.module(root).is_none());
		Rc::make_mut(&mut after).retain(|holder, _| is_own(holder));
		Rc::make_mut(state).extend(Rc::unwrap_or_clone(after));
		for spot in self.handled(handler) {
			let loan = Loan::given(spot, Access::Rewrite);
			self.rewritten(here, &loan, here, state);
			let handlers = Rc::make_mut(state).entry(None).or_default();
			Rc::make_mut(handlers).entry(loan).or_insert(here);
		}
	}

	/// The part of an argument that the function names by a part of its parameter.
	pub fn part(&self, callee: FunctionId, given: Spot, part: &Spot) -> Spot {
		let cycle = self.known.codes[callee.index()].cycle;
		match cycle.is_some() && cycle == self.code.cycle {
			true => given.join_any(part),
			false => given.join(part),
		}
	}

	pub fn place_handles(&self, place: &Place) -> usize {
		place.value_type(self.code.function).map_or(0, handles)
	}

	/// The handles of the place end or leave it. Another one can stay in the same owner.
	pub fn release(&self, place: &Place, state: &mut State) {
		let spot = self.code.spot(place);
		if self.place_handles(place) > 0
			&& (spot.is_whole() || handles(self.code.root_type(spot.root)) == 1)
		{
			remove(state, &Some(spot.root));
		}
	}

	/// The loans of the handles that the operand gives or lends.
	pub fn held(&self, operand: &Operand, state: &State) -> Loans {
		match operand.place() {
			Some(place) if self.place_handles(place) > 0 => {
				let holder = Some(self.code.spot(place).root);
				(state.get(&holder)).map_or_else(Loans::new, |loans| (**loans).clone())
			}
			_ => Loans::new(),
		}
	}

	/// Leaves handles with these loans in the destination. A refused loan has its error: nothing
	/// follows it any more.
	pub fn keep(&mut self, here: Point, destination: Destination, loans: Loans, state: &mut State) {
		for (loan, began) in loans {
			if let Loan::Place {
				spot,
				access,
				by_name: false,
			} = &loan
				&& self.can_end_before(spot.root, destination)
			{
				self.refusals.push(Refusal {
					problem: Problem::Outlived,
					point: here,
					input: None,
					spot: Some(spot.clone()),
					access: *access,
					began,
				});
				for loans in Rc::make_mut(state).values_mut() {
					Rc::make_mut(loans).remove(&loan);
				}
				continue;
			}
			if let Loan::Place {
				spot,
				access: Access::Follow,
				..
			} = &loan
				&& spot.can_be_removed()
			{
				self.refusals.push(Refusal {
					problem: Problem::Removed,
					point: here,
					input: None,
					spot: Some(spot.clone()),
					access: Access::Follow,
					began,
				});
			}
			self.rewritten(here, &loan, began, state);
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
			let kept = Rc::make_mut(state).entry(holder).or_default();
			Rc::make_mut(kept).entry(loan).or_insert(began);
		}
	}

	/// Refuses that a task uses a place while a block that can change it exists.
	fn rewritten(&mut self, here: Point, loan: &Loan, began: Point, state: &State) {
		if matches!(loan.access(), None | Some(Access::Follow)) {
			return;
		}
		let mut loans = state.values().flat_map(|loans| loans.iter());
		let found = loans.find_map(|(other, &point)| {
			let is_block = |loan: &Loan| loan.access() == Some(Access::Rewrite);
			let (block, task, began) = match is_block(loan) {
				true => (loan, other, began),
				false => (other, loan, point),
			};
			let access = task.access().filter(|access| !access.is_observer())?;
			match block {
				Loan::Place { spot, .. } if is_block(block) && self.uses(task, spot) => {
					Some((spot.clone(), access, began))
				}
				_ => None,
			}
		});
		if let Some((spot, access, began)) = found {
			self.refusals.push(Refusal {
				problem: Problem::Rewritten,
				point: here,
				input: None,
				spot: Some(spot),
				access,
				began,
			});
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
}

fn remove(state: &mut State, holder: &Holder) {
	if state.contains_key(holder) {
		Rc::make_mut(state).remove(holder);
	}
}
