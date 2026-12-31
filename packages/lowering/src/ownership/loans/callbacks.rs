//! What the functions used as values do for the code that calls them.
//!
//! A task can call one: the failure of a function given to a parameter that does not declare it
//! crosses the functions up to the call that lent it, and a task has no such call. One can also
//! change a copy of its argument.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use fa_ir::{Callee, Function, FunctionId, FunctionType, LocalId, Operand, Statement};

use super::super::flow::Point;
use super::code::{Code, Root};
use super::derived::operands;
use super::walk::Walk;
use super::{Access, Problem, Refusal, Summary};

/// The functions that a value can hold, each one after the number of its captures.
type Candidates = Rc<[(usize, FunctionId)]>;

/// The functions that the program uses as values.
pub(super) struct Values<'ir> {
	functions: Vec<(FunctionId, &'ir Function)>,
	/// Those that each type of the program can hold, by the address of the type.
	known: RefCell<HashMap<*const FunctionType, Candidates>>,
}

impl<'ir> Values<'ir> {
	pub fn new(codes: &[Code<'ir>]) -> Self {
		let functions = (0..).map(FunctionId).zip(codes);
		let functions = functions.filter(|(_, code)| code.is_value);
		Self {
			functions: functions.map(|(id, code)| (id, code.function)).collect(),
			known: RefCell::default(),
		}
	}

	fn held_by(&self, signature: &'ir FunctionType) -> Candidates {
		let mut known = self.known.borrow_mut();
		let candidates = known.entry(signature).or_insert_with(|| {
			let given = &signature.parameters;
			let found = self.functions.iter().filter_map(|&(id, function)| {
				let parameters = function.parameters();
				let captured = parameters.len().checked_sub(given.len())?;
				let mut types = parameters[captured..].iter().zip(given);
				let has_type = types.all(|(own, given)| own.value_type == given.value_type);
				has_type.then_some((captured, id))
			});
			found.collect()
		});
		candidates.clone()
	}
}

impl<'ir> Walk<'_, 'ir> {
	/// The functions that a value of this type can hold, each one after the number of its captures.
	pub fn functions_of(&self, signature: &'ir FunctionType) -> Candidates {
		let candidates = self.known.values.held_by(signature);
		let ids = candidates.iter().map(|&(_, id)| id);
		self.asked.borrow_mut().functions.extend(ids);
		candidates
	}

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
			(None, Some(Callee::Indirect(function))) => {
				self.receivers(function, input).into_iter().any(has)
			}
			_ => false,
		});
		given.collect()
	}

	/// Whether a function that waits, called through a value, can change a copy of its argument.
	pub fn changes_copy(&self, callee: Callee, input: usize) -> bool {
		let Callee::Indirect(function) = callee else {
			return false;
		};
		(self.receivers(function, input).into_iter()).any(|(function, parameter)| {
			let mut copies = self.known.summaries[function].copies.iter();
			copies.any(|spot| spot.root == Root::Local(parameter))
		})
	}

	/// The functions that a call through a value can run, each one with the parameter that receives
	/// the input: the one that the value names, or any function of this type.
	fn receivers(&self, function: LocalId, input: usize) -> Vec<(usize, LocalId)> {
		if let Some((_, (id, captures))) = self.code.closure(&function.into()) {
			return vec![(id.index(), local(captures.len() + input))];
		}
		let all = self.functions_of(self.code.function.signature(function));
		let all = all.iter();
		all.map(|&(captured, id)| (id.index(), local(captured + input)))
			.collect()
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
