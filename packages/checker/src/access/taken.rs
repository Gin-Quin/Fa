//! Who owns an argument: a parameter borrows it, except a task, which moves to its callee.

use crate::check::Checker;
use crate::checked::Type;
use crate::scopes::{Body, Rehearsal};
use crate::syntax::{self, Parameter};

use super::Access;

impl Access {
	/// The access of a function that only owns these arguments.
	pub(crate) fn taking(positions: &[usize]) -> Self {
		Self {
			taken: positions.to_vec(),
			..Self::default()
		}
	}

	/// Whether the function owns the argument of this parameter. One that it changes stays with
	/// the caller, which sees the change.
	pub(crate) fn takes(&self, position: usize) -> bool {
		self.taken.contains(&position) && !self.mutates(position)
	}

	pub(super) fn takes_like(&self, other: &Self) -> bool {
		let mut positions = self.taken.iter().chain(&other.taken);
		positions.all(|&position| self.takes(position) == other.takes(position))
	}
}

impl<'tree> Checker<'tree> {
	/// A lambda leaves the owner of each argument as its expected type tells it. The receiver of
	/// a method is always lent.
	pub(crate) fn declare_taken(
		&mut self,
		start: &mut Body<'tree>,
		parameters: &[usize],
		expected: Option<&Access>,
	) {
		if let Some(expected) = expected {
			start.access.interface.taken.clone_from(&expected.taken);
			return;
		}
		for (position, &parameter) in parameters.iter().enumerate() {
			let ty = start.locals[position].value_type;
			let written = match syntax::parameter(self.tree, parameter) {
				Parameter::Typed {
					type_expression, ..
				}
				| Parameter::Destructured {
					type_expression, ..
				} => type_expression,
				Parameter::Untyped(name) if self.text(name) == "self" => continue,
				_ => syntax::spread(self.tree, parameter).unwrap_or(parameter),
			};
			if ty.is_some_and(|ty| self.types.takes(ty)) && self.takes_always(start, written) {
				start.access.interface.taken.push(position);
			}
		}
	}

	/// A type argument never changes who owns a parameter: the type must hold a task by itself.
	pub(crate) fn takes_always(&mut self, start: &mut Body<'tree>, written: usize) -> bool {
		let plain = |ty| {
			if self.types.takes(ty) {
				Type::Boolean
			} else {
				ty
			}
		};
		let plain = self.generics.active.with_types(plain);
		if plain == self.generics.active {
			return true;
		}
		let bindings = std::mem::replace(&mut self.generics.active, plain);
		let rehearsing = self.loops.rehearsing.replace(Rehearsal::Loop);
		let ty = self.parameter_type(start, written);
		self.loops.rehearsing = rehearsing;
		self.generics.active = bindings;
		ty.is_none_or(|ty| self.types.takes(ty))
	}
}
