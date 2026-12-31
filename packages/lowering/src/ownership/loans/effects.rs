//! What a function does to the values that every thread can reach, itself and through each function
//! that it can run. The rounds of a parallel loop need all of it: one missed change is a race.
//!
//! A call through a value runs the closure that this value names, when the function shows it. Any
//! other one can be each function of the same type that the program uses as a value.

use std::collections::BTreeSet;

use fa_ir::{
	Builtin, Callee, FunctionId, FunctionType, LocalId, ModuleId, Operand, Ownership, Place,
	Statement, Type,
};

use super::super::flow::Point;
use super::super::places;
use super::code::{Closure, Root, handles};
use super::uses::Act;
use super::walk::Walk;

#[derive(Clone, Default, PartialEq)]
pub(super) struct Effects {
	/// The values of the modules that it reads, and those that it changes.
	pub reads: BTreeSet<ModuleId>,
	pub changes: BTreeSet<ModuleId>,
	/// Its parameters whose function it runs. Only the callers know what this function does.
	pub runs: BTreeSet<LocalId>,
	/// Whether it uses the observers of its thread, or a task that another function made.
	pub is_tied: bool,
	/// Whether it starts a task. A blocking call ends those that the caller doesn't see.
	pub starts: bool,
	/// Whether a function that nothing names reads or changes the places that it captured.
	pub reads_captured: bool,
	pub changes_captured: bool,
}

impl Effects {
	/// Adds what another function does. What its parameters do depends on the call.
	pub fn add(&mut self, other: &Self) {
		self.reads.extend(&other.reads);
		self.changes.extend(&other.changes);
		self.is_tied |= other.is_tied;
		self.starts |= other.starts;
		self.reads_captured |= other.reads_captured;
		self.changes_captured |= other.changes_captured;
	}
}

impl<'ir> Walk<'_, 'ir> {
	/// What the statement does, for the callers of the function.
	pub fn effects(&self, point: Point, statement: &'ir Statement) -> Effects {
		let mut found = self.effects_of_calls(point, statement);
		for (spot, act, _) in self.accesses(statement) {
			if let Some(module) = self.code.module(spot.root) {
				match act {
					Act::Read => found.reads.insert(module),
					_ => found.changes.insert(module),
				};
			}
		}
		let mut handled = self.handled_roots(statement).into_iter();
		found.is_tied |= handled.any(|root| self.code.module(root).is_some());
		found
	}

	/// What the functions that the statement runs do.
	pub fn effects_of_calls(&self, point: Point, statement: &'ir Statement) -> Effects {
		let mut found = Effects::default();
		match statement {
			Statement::Defer { destructor, .. }
			| Statement::Finalize { destructor, .. }
			| Statement::DeferChild { destructor, .. }
			| Statement::Drop {
				destructor: Some(destructor),
				..
			} => self.run_function(*destructor, &[], &mut found),
			// Nobody waits for the end of this task.
			Statement::Start(_) => found.is_tied = true,
			_ => {}
		}
		let inputs: Vec<_> = statement.inputs().iter().collect();
		match statement.callee() {
			Some(Callee::Function(id)) => self.run_function(id, &inputs, &mut found),
			Some(Callee::Indirect(local)) => {
				self.run_value(&local.into(), &inputs, &mut found);
				if self
					.sites
					.is_some_and(|sites| sites[point].changes_arguments)
				{
					(found.changes, found.changes_captured) = Default::default();
				}
				self.run_given(&inputs, &mut found);
			}
			Some(Callee::Builtin(builtin)) => {
				// The end of an observer comes with its declaration.
				found.is_tied |= builtin.observes() && builtin != Builtin::ObserverEnd
					|| builtin == Builtin::WorkerRead;
				self.run_given(&inputs, &mut found);
			}
			None => {}
		}
		found.starts |= statement.start().is_some();
		found.starts &= !self.blocks(statement);
		found
	}

	/// The owners of the places with tasks or observers that the statement uses.
	pub fn handled_roots(&self, statement: &'ir Statement) -> Vec<Root> {
		let mut pending: Vec<_> = places::reads(statement)
			.into_iter()
			.chain(statement.inputs())
			.filter_map(|operand| operand.place().cloned())
			.collect();
		match statement {
			Statement::Assign { place, .. } | Statement::Finalize { place, .. } => {
				pending.push(place.clone());
			}
			_ => {}
		}
		pending.extend(match statement.callee() {
			Some(Callee::Indirect(local)) => Some(local.into()),
			_ => None,
		});
		let mut roots = Vec::new();
		while let Some(place) = pending.pop() {
			if let Some((_, (_, captures))) = self.code.closure(&place) {
				pending.extend(captures.iter().filter_map(Operand::place).cloned());
			} else if self.place_handles(&place) > 0 {
				roots.push(self.code.root(self.code.spot(&place).root));
			}
		}
		roots
	}

	/// Whether the statement keeps the thread until a function that waits has ended.
	fn blocks(&self, statement: &Statement) -> bool {
		let is_async = |callee| match callee {
			Callee::Function(id) => self.code.program.function(id).is_async,
			Callee::Indirect(local) => self.code.function.signature(local).is_async,
			Callee::Builtin(_) => false,
		};
		(statement.call()).is_some_and(|call| call.blocks && is_async(call.callee))
	}

	fn run_function(&self, id: FunctionId, arguments: &[&'ir Operand], found: &mut Effects) {
		let effects = &self.known.summaries[id.index()].effects;
		found.add(effects);
		for parameter in &effects.runs {
			match arguments.get(parameter.index()).and_then(|a| a.place()) {
				Some(place) => self.run_value(place, &[], found),
				None => {
					let parameter = self.code.program.function(id).local(*parameter);
					self.run_any(&parameter.value_type, &mut Vec::new(), found);
				}
			}
		}
	}

	/// The function that a place holds runs with these arguments. The caller counts the functions
	/// among them, which an unknown function can run.
	pub fn run_value(&self, place: &Place, arguments: &[&'ir Operand], found: &mut Effects) {
		if let Some((id, captures)) = self.lasting_closure(place) {
			let arguments: Vec<_> = captures.iter().chain(arguments.iter().copied()).collect();
			return self.run_function(id, &arguments, found);
		}
		if let Some(parameter) = self.given_function(place) {
			found.runs.insert(parameter);
		} else if let Some(ty) = place.value_type(self.code.function) {
			self.run_any(ty, &mut Vec::new(), found);
		}
	}

	/// The closure that the place holds all along.
	pub fn lasting_closure(&self, place: &Place) -> Option<Closure<'ir>> {
		let named = self.code.closure(place);
		let lasting = named.filter(|&(local, _)| !self.can_be_replaced(local));
		lasting.map(|(_, closure)| closure)
	}

	/// Whether another function gives another value to this one of a module.
	fn can_be_replaced(&self, local: LocalId) -> bool {
		let module = self.code.module(Root::Local(local));
		module.is_some_and(|module| {
			self.asked.borrow_mut().changes = true;
			self.known.changed.contains(&module)
		})
	}

	/// An unknown function can run those that it receives.
	fn run_given(&self, arguments: &[&'ir Operand], found: &mut Effects) {
		for place in arguments.iter().filter_map(|argument| argument.place()) {
			if let Some(Type::Function(_)) = place.value_type(self.code.function) {
				self.run_value(place, &[], found);
			}
		}
	}

	/// The parameter that gives the function in this place, when nothing replaces it.
	fn given_function(&self, place: &Place) -> Option<LocalId> {
		let parameter = self.code.parameter_of(place)?;
		let declared = self.code.function.local(parameter);
		let is_function = matches!(declared.value_type, Type::Function(_));
		let can_change =
			declared.ownership == Ownership::Mutable || self.code.replaced.contains(&parameter);
		(is_function && !can_change).then_some(parameter)
	}

	/// The functions that a value of this type can hold, each one after the number of its captures.
	pub fn functions_of<'a>(
		&'a self,
		signature: &'a FunctionType,
	) -> impl Iterator<Item = (usize, FunctionId)> + 'a {
		let given = &signature.parameters;
		let found = self.known.values.iter().filter_map(move |&id| {
			let parameters = self.known.codes[id.index()].function.parameters();
			let captured = parameters.len().checked_sub(given.len())?;
			let mut types = parameters[captured..].iter().zip(given);
			let has_type = types.all(|(own, given)| own.value_type == given.value_type);
			has_type.then_some((captured, id))
		});
		found.inspect(|&(_, id)| _ = self.asked.borrow_mut().functions.insert(id))
	}

	/// Any function of this type runs, with captures that nothing here shows.
	fn run_any<'a>(&'a self, ty: &'a Type, seen: &mut Vec<&'a Type>, found: &mut Effects) {
		let Type::Function(signature) = ty else {
			return;
		};
		if seen.contains(&ty) {
			return;
		}
		seen.push(ty);
		for (captured, id) in self.functions_of(signature) {
			let (code, summary) = (
				&self.known.codes[id.index()],
				&self.known.summaries[id.index()],
			);
			let captured = &code.function.parameters()[..captured];
			found.add(&summary.effects);
			for (local, parameter) in (0..).map(LocalId).zip(captured) {
				if let Type::Function(_) = parameter.value_type {
					if summary.effects.runs.contains(&local) {
						self.run_any(&parameter.value_type, seen, found);
					}
				} else if handles(&parameter.value_type) > 0 {
					found.is_tied = true;
				} else if code.borrows.contains(&local) {
					let mut changed = summary.changes.iter().map(|spot| spot.root);
					match changed.any(|root| root == Root::Local(local)) {
						true => found.changes_captured = true,
						false => found.reads_captured = true,
					}
				}
			}
		}
	}
}
