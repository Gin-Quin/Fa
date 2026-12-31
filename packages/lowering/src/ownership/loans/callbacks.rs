//! What the functions used as values do for the code that calls them.
//!
//! A task can call one: the failure of a function given to a parameter that does not declare it
//! crosses the functions up to the call that lent it, and a task has no such call. One can also
//! change a copy of its argument.

use std::collections::BTreeSet;

use fa_ir::{Callee, LocalId, Operand, Statement};

use super::super::flow::Point;
use super::code::Root;
use super::derived::operands;
use super::walk::Walk;
use super::{Access, Problem, Refusal, Summary};

impl<'ir> Walk<'_, 'ir> {
	/// Finds the parameters whose function a task can call. Refuses to lend them a function whose
	/// failure they do not declare.
	pub fn started_callbacks(&mut self) {
		for (here, &statement) in self.code.flow.steps.iter().enumerate() {
			let started = match statement.start() {
				Some(start) => start.arguments.iter().enumerate().collect(),
				None => self.given(statement, |summary| &summary.started),
			};
			for (input, argument) in started {
				match argument {
					Operand::Forward(_) => self.refusals.push(failing(here, input)),
					_ => {
						let started = self.code.parameter_functions(argument);
						self.summary.started.extend(started);
					}
				}
			}
		}
	}

	/// The inputs that the statement gives to some of the parameters of what it calls, starts or
	/// captures.
	pub fn given(
		&self,
		statement: &'ir Statement,
		parameters: impl Fn(&Summary) -> &BTreeSet<LocalId>,
	) -> Vec<(usize, &'ir Operand)> {
		let has = |(function, parameter): (usize, LocalId)| {
			parameters(&self.known.summaries[function]).contains(&parameter)
		};
		let inputs = statement.inputs().iter().enumerate();
		let known = operands(statement).map(|(id, _)| id.index());
		let given = inputs.filter(|&(input, _)| match (known, statement.callee()) {
			(Some(function), _) => has((function, local(input))),
			(None, Some(Callee::Indirect(function))) => self.receivers(function, input).any(has),
			_ => false,
		});
		given.collect()
	}

	/// Whether a function that waits, called through a value, can change a copy of its argument.
	pub fn changes_copy(&self, callee: Callee, input: usize) -> bool {
		let Callee::Indirect(function) = callee else {
			return false;
		};
		(self.receivers(function, input)).any(|(function, parameter)| {
			let mut copies = self.known.summaries[function].copies.iter();
			copies.any(|spot| spot.root == Root::Local(parameter))
		})
	}

	/// The functions that a call through a value can run, each one with the parameter that receives
	/// the input: the one that the value names, or any function of this type.
	fn receivers(&self, function: LocalId, input: usize) -> impl Iterator<Item = (usize, LocalId)> {
		let named = self.code.closure(&function.into());
		let named = named.map(|(_, (id, captures))| (id.index(), local(captures.len() + input)));
		let all = self.functions_of(self.code.function.signature(function));
		let all = all.filter(move |_| named.is_none());
		let all = all.map(move |(captured, id)| (id.index(), local(captured + input)));
		named.into_iter().chain(all)
	}
}

fn local(position: usize) -> LocalId {
	LocalId(position as u32)
}

fn failing(here: Point, input: usize) -> Refusal {
	Refusal {
		problem: Problem::Failing,
		point: here,
		input: Some(input),
		spot: None,
		access: Access::Read,
		began: here,
	}
}
