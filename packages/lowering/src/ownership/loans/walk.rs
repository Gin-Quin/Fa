//! Follows the tasks and the observers of a function through its statements.

use std::collections::BTreeMap;

use fa_ir::{LocalId, Operand, Place, Statement};

use super::super::flow::Point;
use super::code::{Code, Root, handles};
use super::uses::Act;
use super::{Holder, Loan, Loans, Problem, Refusal, Summary};

pub(super) type State = BTreeMap<Holder, Loans>;

/// Where the loans of a handle go.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Destination {
	Holder(Holder),
	Result,
}

pub(super) struct Walk<'a, 'ir> {
	pub code: &'a Code<'ir>,
	pub summaries: &'a [Summary],
	pub summary: Summary,
	pub refusals: Vec<Refusal>,
}

impl<'a, 'ir> Walk<'a, 'ir> {
	/// What the function does with handles, and its errors.
	pub fn run(code: &'a Code<'ir>, summaries: &'a [Summary]) -> (Summary, Vec<Refusal>) {
		let mut walk = Self {
			code,
			summaries,
			summary: Summary::default(),
			refusals: Vec::new(),
		};
		walk.changes();
		walk.started_callbacks();
		if !code.has_handles() && !walk.receives_handles() {
			return (walk.summary, walk.refusals);
		}
		let refused = std::mem::take(&mut walk.refusals);
		let states = walk.states();
		walk.refusals = refused;
		for (point, state) in states.into_iter().enumerate() {
			if let Some(state) = state {
				walk.step(point, state);
			}
		}
		(walk.summary, walk.refusals)
	}

	/// The places of others that the function changes, before any task that it starts and forgets.
	fn changes(&mut self) {
		for statement in &self.code.flow.steps {
			if !matches!(statement, Statement::Start(_)) {
				for (spot, act, _) in self.accesses(statement) {
					let is_seen =
						self.code.is_changeable(spot.root) || self.code.module(spot.root).is_some();
					if act != Act::Read && is_seen {
						self.summary.changes.insert(spot);
					}
				}
			}
		}
	}

	/// Whether a callee can leave a handle in a value of a module.
	fn receives_handles(&self) -> bool {
		self.code.function.references().any(|reference| {
			matches!(reference, fa_ir::Reference::Function(id)
				if !self.summaries[id.index()].kept.is_empty())
		})
	}

	/// The handles that exist before each statement that can run.
	fn states(&mut self) -> Vec<Option<State>> {
		let code = self.code;
		let mut states: Vec<Option<State>> = vec![None; code.flow.steps.len()];
		let parameters = code.function.parameters().iter().zip(0..);
		let parameters = parameters.filter(|(parameter, _)| handles(&parameter.value_type) > 0);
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

	/// Adds the handles that reach a statement. A local that its block drops holds none.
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

	/// The handles after the statement when it succeeds, then when it fails.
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
				state.remove(&Some(Root::Local(*local)));
			}
			Statement::Finalize { place, .. } => self.release(place, &mut state),
			_ => {}
		}
		[state, failure]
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
			state.remove(&Some(spot.root));
		}
	}

	/// The loans of the handles that the operand gives or lends.
	pub fn held(&self, operand: &Operand, state: &State) -> Loans {
		match operand.place() {
			Some(place) if self.place_handles(place) > 0 => {
				let holder = Some(self.code.spot(place).root);
				state.get(&holder).cloned().unwrap_or_default()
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
				state.values_mut().for_each(|loans| {
					loans.remove(&loan);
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
}
