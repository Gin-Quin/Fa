//! What a call or a start lends to tasks, and the tasks that it gives or leaves.

use fa_ir::{
	Builtin, Call, Callee, FunctionId, FunctionType, LocalId, Operand, Ownership, Place, Start,
	Type,
};

use super::super::flow::Point;
use super::code::{Closure, Root, Spot, is_scalar, tasks};
use super::uses::Changes;
use super::walk::{Destination, State, Walk};
use super::{Loan, Loans, Problem, Refusal};

impl<'ir> Walk<'_, 'ir> {
	/// The task reads the place of the operand, with the tasks inside it, and can change some
	/// parts of it.
	fn lend(&mut self, here: Point, operand: &Operand, changes: Changes, state: &State) -> Loans {
		let mut loans = self.held(operand, state);
		for place in lent(operand) {
			let read = [(self.code.spot(place), false)];
			self.share(here, &read[0].0);
			let changed = self.changed(place, changes);
			let spots = read.into_iter().chain(changed.map(|spot| (spot, true)));
			loans.extend(spots.map(|(spot, changes)| {
				let loan = Loan::Place {
					spot,
					changes,
					by_name: false,
				};
				(loan, here)
			}));
		}
		loans
	}

	/// The task can call the function: it uses the places that the function captured. The values
	/// that it captured belong to the function itself, which the task can own.
	fn lend_closure(
		&mut self,
		here: Point,
		(local, (id, captures)): (LocalId, Closure<'ir>),
		is_owned: bool,
		state: &State,
	) -> Loans {
		let mut loans = Loans::new();
		let parameters = self.code.program.function(id).parameters();
		for (capture, position) in captures.iter().zip(0..parameters.len()) {
			if let Operand::Borrow(place) = capture {
				match self.code.closure(place) {
					Some(inner) => loans.extend(self.lend_closure(here, inner, false, state)),
					None => {
						let changes = Changes::Of(id, position);
						loans.extend(self.lend(here, capture, changes, state));
					}
				}
			}
		}
		if !captures.is_empty() && !is_owned {
			let operand = Operand::Place(local.into());
			loans.extend(self.lend(here, &operand, Changes::None, state));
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
			return Some(self.lend_closure(here, closure, false, state));
		}
		let expected = &self
			.code
			.program
			.function(callee)
			.local(parameter)
			.value_type;
		let mut loans = Loans::new();
		for place in lent(argument) {
			let given = place.value_type(self.code.function);
			let is_same = given == Some(expected);
			let is_lent_itself = !matches!(argument, Operand::Gather(_))
				&& given.is_some_and(|given| given.alternatives().contains(expected));
			let spot = self.code.spot(place).join(&spot.path, is_same);
			if !is_same && !is_lent_itself {
				self.refusals.push(Refusal {
					problem: Problem::Converted,
					point: here,
					input: None,
					spot: Some(self.code.spot(place)),
					changes,
					began: here,
				});
			}
			self.share(here, &spot);
			let loan = Loan::Place {
				spot,
				changes,
				by_name: false,
			};
			loans.insert(loan, here);
		}
		Some(loans)
	}

	/// Finds a value of a module that a task is given. Whether other tasks can change it is known
	/// once every function is.
	fn share(&mut self, here: Point, spot: &Spot) {
		if self.code.module(spot.root).is_some() {
			self.refusals.push(Refusal {
				problem: Problem::Shared,
				point: here,
				input: None,
				spot: Some(spot.clone()),
				changes: false,
				began: here,
			});
		}
	}

	pub fn start(
		&mut self,
		here: Point,
		start: &Start,
		is_detached: bool,
		state: &mut State,
	) -> Loans {
		let arguments: Vec<_> = start.arguments.iter().collect();
		let mut loans = self.known_call(here, start.function, &arguments, state);
		let parameters = self.code.program.function(start.function).parameters();
		for (position, (&argument, parameter)) in arguments.iter().zip(parameters).enumerate() {
			let place = argument.place();
			if let Some(closure) = place.and_then(|place| self.code.closure(place)) {
				let is_owned = parameter.ownership == Ownership::Owned;
				loans.extend(self.lend_closure(here, closure, is_owned, state));
				continue;
			}
			loans.extend(match parameter.ownership {
				Ownership::Owned => self.held(argument, state),
				Ownership::Borrowed
					if is_scalar(&parameter.value_type)
						|| place
							.and_then(|place| place.value_type(self.code.function))
							.is_some_and(is_scalar) =>
				{
					Loans::new()
				}
				_ => {
					let changes = Changes::Of(start.function, position);
					self.lend(here, argument, changes, state)
				}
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
	pub fn call(&mut self, here: Point, call: &Call, state: &mut State) -> Loans {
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
					// The code that gives this task to an unknown function keeps it already.
					None if matches!(loan, Loan::Held(_)) => {}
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
		let FunctionType {
			parameters, result, ..
		} = self.code.function.signature(function);
		let gives_task = tasks(result) > 0
			|| (parameters.iter()).any(|parameter| {
				parameter.ownership == Ownership::Mutable && tasks(&parameter.value_type) > 0
			});
		let mut loans = Loans::new();
		if gives_task {
			loans = self.lend(here, &Operand::Place(function.into()), Changes::None, state);
		}
		for (&argument, parameter) in arguments.iter().zip(parameters) {
			if parameter.ownership == Ownership::Owned {
				let given = self.held(argument, state);
				self.keep(here, Destination::Holder(None), given, state);
			} else if !gives_task {
				// Nothing uses the argument after the call.
			} else if let Some(closure) = argument.place().and_then(|p| self.code.closure(p)) {
				loans.extend(self.lend_closure(here, closure, false, state));
			} else {
				let changes = match parameter.ownership {
					Ownership::Mutable => Changes::All,
					_ => Changes::None,
				};
				if changes == Changes::All || !is_scalar(&parameter.value_type) {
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
}

/// The places that a call can lend through the operand.
pub(super) fn lent(operand: &Operand) -> Vec<&Place> {
	match operand {
		Operand::Gather(parts) => parts.iter().map(|part| &part.place).collect(),
		Operand::Constant(_) | Operand::Copy(_) => Vec::new(),
		_ => operand.place().into_iter().collect(),
	}
}
