//! What a call or a start lends to tasks and observers, and the handles that it gives or leaves.

use std::iter;

use fa_ir::{
	Builtin, Call, Callee, FunctionId, FunctionType, LocalId, Operand, Ownership, Place, Start,
	Type,
};

use super::super::flow::Point;
use super::code::{Closure, Root, Spot, handles};
use super::uses::Changes;
use super::walk::{Destination, State, Walk};
use super::{Access, Loan, Loans, Problem, Refusal};

impl<'ir> Walk<'_, 'ir> {
	/// The task or the observer uses the place of the operand, with the handles inside it. It can
	/// change some parts of it, and a task can compute a derived value again.
	fn lend(
		&mut self,
		here: Point,
		operand: &Operand,
		(is_followed, changes): (bool, Changes),
		state: &State,
	) -> Loans {
		let mut loans = self.held(operand, state);
		let (access, change) = match is_followed {
			true => (Access::Follow, Access::Rewrite),
			false => (Access::Read, Access::Change),
		};
		for place in self.code.lent(operand) {
			self.lend_part(
				here,
				place,
				self.code.spot(place),
				access,
				state,
				&mut loans,
			);
			let changed = self.changed(place, changes);
			loans.extend(changed.map(|(spot, _)| (Loan::given(spot, change), here)));
		}
		loans
	}

	/// The task or the observer uses this part of a place that the code gives.
	fn lend_part(
		&mut self,
		here: Point,
		place: &Place,
		part: Spot,
		access: Access,
		state: &State,
		loans: &mut Loans,
	) {
		let is_computed = self.code.is_computed(&part);
		let part = match access {
			Access::Follow if is_computed => part.content(),
			_ => part,
		};
		let others = match access {
			// It reads the bounds of a slice in the local that has them. A task has its own.
			Access::Follow if self.code.is_slice(place) => {
				let bounds = Spot::whole(Root::Local(place.local));
				vec![Loan::given(bounds, access)]
			}
			Access::Follow | Access::Rewrite => Vec::new(),
			Access::Read | Access::Change => {
				let mut sources = self.sources(part.root, state);
				// The code that has the observer too computes it again after each wait.
				if !is_computed {
					sources.retain(|source| !self.is_shared(source));
				}
				sources
			}
		};
		let lent = iter::once(Loan::given(part, access)).chain(others);
		self.lend_all(here, lent, loans);
	}

	fn is_shared(&self, loan: &Loan) -> bool {
		matches!(loan, Loan::Place { spot, .. } if self.code.module(spot.root).is_some())
	}

	fn lend_all(&mut self, here: Point, lent: impl Iterator<Item = Loan>, loans: &mut Loans) {
		for loan in lent {
			if let Loan::Place { spot, access, .. } = &loan {
				self.share(here, spot, *access);
			}
			loans.insert(loan, here);
		}
	}

	/// The task or the observer can call the function: it uses the places that the function
	/// captured. The values that it captured belong to the function itself, which the task can own.
	fn lend_closure(
		&mut self,
		here: Point,
		(local, (id, captures)): (LocalId, Closure<'ir>),
		(is_owned, is_followed): (bool, bool),
		state: &State,
	) -> Loans {
		let mut loans = Loans::new();
		let parameters = self.code.program.function(id).parameters();
		for (capture, position) in captures.iter().zip(0..parameters.len()) {
			let is_borrowed = matches!(capture, Operand::Borrow(_));
			if let Some(inner) = capture.place().and_then(|place| self.code.closure(place)) {
				let holds = (!is_borrowed, is_followed);
				loans.extend(self.lend_closure(here, inner, holds, state));
			} else if is_borrowed {
				let is_followed = is_followed || parameters[position].is_live;
				let used = (is_followed, Changes::Of(id, position));
				loans.extend(self.lend(here, capture, used, state));
			}
		}
		// A task takes the value of a function, and an observer looks at its place.
		let is_constant = match is_followed {
			true => self.code.function.local(local).is_static,
			false => captures.is_empty(),
		};
		if !is_owned && !is_constant {
			let operand = Operand::Place(local.into());
			loans.extend(self.lend(here, &operand, (is_followed, Changes::None), state));
		}
		let captures: Vec<_> = captures.iter().collect();
		let summaries = self.known.summaries;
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
		let (spot, access, by_name) = match loan {
			Loan::Held(parameter) => {
				let argument = arguments.get(parameter.index())?;
				return Some(self.held(argument, state));
			}
			Loan::Sources(parameter) => {
				let argument = arguments.get(parameter.index())?;
				let value = argument.place().map(|place| self.code.spot(place).root);
				let sources = value.map(|value| self.sources(value, state));
				let mut loans = Loans::new();
				self.lend_all(here, sources.into_iter().flatten(), &mut loans);
				return Some(loans);
			}
			Loan::Place {
				spot,
				access,
				by_name,
			} => (spot, *access, *by_name),
		};
		let Root::Local(parameter) = spot.root else {
			let mut spot = spot.clone();
			spot.root = self.code.root(spot.root);
			let loan = Loan::Place {
				spot,
				access,
				by_name,
			};
			return Some(Loans::from([(loan, here)]));
		};
		let argument = *arguments.get(parameter.index())?;
		if let Some(closure) = argument.place().and_then(|place| self.code.closure(place)) {
			let holds = (false, access.is_observer());
			return Some(self.lend_closure(here, closure, holds, state));
		}
		let expected = &self
			.code
			.program
			.function(callee)
			.local(parameter)
			.value_type;
		let mut loans = Loans::new();
		if self.refuses_copy(here, argument, expected, access) {
			return Some(loans);
		}
		for place in self.code.lent(argument) {
			let part = self.part(callee, self.code.given(place, expected), spot);
			self.lend_part(here, place, part, access, state, &mut loans);
		}
		Some(loans)
	}

	/// A call that converts an argument lends a copy, which nothing can use after it.
	fn refuses_copy(
		&mut self,
		here: Point,
		argument: &Operand,
		expected: &Type,
		access: Access,
	) -> bool {
		if self.code.is_lent_itself(argument, expected) {
			return false;
		}
		let places = self.code.lent(argument).into_iter();
		self.refusals.extend(places.map(|place| Refusal {
			problem: Problem::Converted,
			point: here,
			input: None,
			spot: Some(self.code.spot(place)),
			access,
			began: here,
		}));
		true
	}

	/// Finds a value of a module that a task is given. Whether other tasks can change it is known
	/// once every function is.
	fn share(&mut self, here: Point, spot: &Spot, access: Access) {
		if !access.is_observer() && self.code.module(spot.root).is_some() {
			self.refusals.push(Refusal {
				problem: Problem::Shared,
				point: here,
				input: None,
				spot: Some(spot.clone()),
				access,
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
				loans.extend(self.lend_closure(here, closure, (is_owned, false), state));
				continue;
			}
			loans.extend(match parameter.ownership {
				// The task owns the copy of a converted object. The object can't change meanwhile:
				// the task would not see it.
				Ownership::Owned if self.code.converted(argument).is_none() => {
					self.held(argument, state)
				}
				Ownership::Borrowed
					if !parameter.is_followed
						&& (parameter.value_type.is_scalar()
							|| place
								.and_then(|place| place.value_type(self.code.function))
								.is_some_and(Type::is_scalar)) =>
				{
					Loans::new()
				}
				_ => {
					let used = (parameter.is_live, Changes::Of(start.function, position));
					self.lend(here, argument, used, state)
				}
			});
		}
		if is_detached {
			self.detach(here, loans);
			return Loans::new();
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
				Loan::Place { spot, access, .. } if matches!(spot.root, Root::Local(_)) => {
					self.refusals.push(Refusal {
						problem: Problem::Detached,
						point: here,
						input: None,
						spot: Some(spot),
						access,
						began,
					});
				}
				Loan::Place { .. } | Loan::Sources(_) => {}
			}
		}
	}

	/// The loans of the handles that the call gives.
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
		let result = match receiver.value_type(self.code.function).map(Type::unfold) {
			Some(Type::Task(task)) => Some(&task.result),
			_ => None,
		};
		let gives_handle = result.is_some_and(|result| handles(result) > 0);
		let gives_task = result.is_some_and(Type::holds_task);
		match builtin {
			Builtin::ObserverWatch | Builtin::ObserverDerive => {
				self.observe(here, receiver, &call.arguments[1], state);
				Loans::new()
			}
			// The task that it gives still uses what the first one was given.
			Builtin::TaskWait if gives_handle => Loans::new(),
			Builtin::TaskWait | Builtin::TaskCancel | Builtin::ObserverEnd => {
				self.release(receiver, state);
				Loans::new()
			}
			Builtin::TaskResult if gives_handle => {
				let mut loans = self.held(&call.arguments[0], state);
				self.release(receiver, state);
				// The task has ended: its places are free again, except those of its result.
				if !gives_task {
					let is_free = |access: Access| !access.is_observer();
					loans.retain(|loan, _| !loan.access().is_some_and(is_free));
				}
				loans
			}
			_ => Loans::new(),
		}
	}

	/// The observer owns its code. That of a derived value stores the value beside the observer. Each
	/// run of a block can leave again elsewhere what the first one leaves.
	fn observe(&mut self, here: Point, observer: &Place, code: &Operand, state: &mut State) {
		let holder = self.code.spot(observer).root;
		let closure = code.place().and_then(|place| self.code.closure(place));
		let closure = closure.expect("an observer runs a function of the program");
		let mut loans = self.lend_closure(here, closure, (true, true), state);
		loans.extend(self.callback(here, code, state));
		let read = self.known.summaries[closure.1.0.index()].reads.iter();
		let read = read.map(|&module| Spot::whole(self.code.root(Root::Module(module))));
		loans.extend(read.map(|spot| {
			let loan = Loan::Place {
				spot,
				access: Access::Follow,
				by_name: true,
			};
			(loan, here)
		}));
		loans.retain(|loan, _| !matches!(loan, Loan::Place { spot, .. } if spot.root == holder));
		self.keep(here, Destination::Holder(Some(holder)), loans, state);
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
		let summaries = self.known.summaries;
		for loan in &summaries[id.index()].result {
			let given = self.translate(here, loan, id, arguments, state);
			loans.extend(given.unwrap_or_default());
		}
		loans
	}

	/// A function given to a call can run during it. Gives the loans of what it leaves somewhere.
	fn callback(&mut self, here: Point, argument: &Operand, state: &mut State) -> Loans {
		match argument.place().and_then(|place| self.code.closure(place)) {
			Some((_, closure)) => self.runs(here, closure, state),
			None => Loans::new(),
		}
	}

	pub fn runs(&mut self, here: Point, (id, captures): Closure, state: &mut State) -> Loans {
		let captures: Vec<_> = captures.iter().collect();
		let mut left = self.kept(here, id, &captures, state);
		for capture in captures {
			left.extend(self.callback(here, capture, state));
		}
		left
	}

	/// Adds the handles that the callee leaves somewhere, and gives their loans.
	fn kept(
		&mut self,
		here: Point,
		id: FunctionId,
		arguments: &[&Operand],
		state: &mut State,
	) -> Loans {
		let mut left = Loans::new();
		let summaries = self.known.summaries;
		for (kept, loans) in &summaries[id.index()].kept {
			let (holder, is_known) = match kept {
				Some(Root::Local(parameter)) => {
					let argument = arguments.get(parameter.index());
					let place = argument.and_then(|argument| argument.place());
					let holder = place.map(|place| self.code.spot(place).root);
					(holder, argument.is_some())
				}
				_ => (kept.map(|root| self.code.root(root)), true),
			};
			for loan in loans {
				match (self.translate(here, loan, id, arguments, state), loan) {
					(Some(loans), _) => {
						left.extend(loans.clone());
						self.keep(here, Destination::Holder(holder), loans, state);
					}
					// The code that gives both to an unknown function counts on it.
					(None, Loan::Place { access, .. }) if is_known => self.hide(here, *access),
					_ => {}
				}
			}
		}
		left
	}

	/// Refuses to use as a value a function that leaves in a parameter an observer of this same
	/// parameter: the code that calls an unknown function does not expect it.
	pub fn follows_itself(&mut self, here: Point, id: FunctionId, captured: usize) {
		let kept = self.known.summaries[id.index()].kept.iter();
		let mut own = kept.filter(|(holder, loans)| {
			let is_own = |loan: &Loan| matches!(loan, Loan::Place { spot, .. } if Some(spot.root) == **holder);
			matches!(holder, Some(Root::Local(parameter)) if parameter.index() >= captured)
				&& loans.iter().any(is_own)
		});
		if own.next().is_some() {
			self.hide(here, Access::Follow);
		}
	}

	fn hide(&mut self, here: Point, access: Access) {
		self.refusals.push(Refusal {
			problem: Problem::Hidden,
			point: here,
			input: None,
			spot: None,
			access,
			began: here,
		});
	}

	/// A function that the code does not know can give each argument to the task or to the observer
	/// of its result, and keep each task that it receives.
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
		let changed = parameters.iter().filter_map(|parameter| {
			(parameter.ownership == Ownership::Mutable).then_some(&parameter.value_type)
		});
		let holders = Vec::from_iter(iter::once(result).chain(changed));
		let gives_handle = holders.iter().any(|ty| handles(ty) > 0);
		let is_followed = !holders.iter().any(|ty| ty.holds_task());
		let mut loans = Loans::new();
		if gives_handle {
			let used = (is_followed, Changes::None);
			loans = self.lend(here, &Operand::Place(function.into()), used, state);
		}
		for (&argument, parameter) in arguments.iter().zip(parameters) {
			if parameter.ownership == Ownership::Owned {
				let given = self.held(argument, state);
				self.keep(here, Destination::Holder(None), given, state);
			} else if !gives_handle {
				// Nothing uses the argument after the call.
			} else if let Some(closure) = argument.place().and_then(|p| self.code.closure(p)) {
				loans.extend(self.lend_closure(here, closure, (false, is_followed), state));
			} else if parameter.ownership == Ownership::Mutable || !parameter.value_type.is_scalar()
			{
				let access = if is_followed {
					Access::Follow
				} else {
					Access::Read
				};
				let changes = match parameter.ownership {
					Ownership::Mutable => Changes::All,
					_ => Changes::None,
				};
				if !self.refuses_copy(here, argument, &parameter.value_type, access) {
					loans.extend(self.lend(here, argument, (is_followed, changes), state));
				}
			}
			self.callback(here, argument, state);
		}
		for (&argument, parameter) in arguments.iter().zip(parameters) {
			if parameter.ownership == Ownership::Mutable
				&& let Some(place) = argument.place()
				&& self.place_handles(place) > 0
			{
				let own = self.code.spot(place);
				let mut kept = loans.clone();
				kept.retain(
					|loan, _| !matches!(loan, Loan::Place { spot, .. } if spot.overlaps(&own)),
				);
				self.keep(here, Destination::Holder(Some(own.root)), kept, state);
			}
		}
		loans
	}
}
