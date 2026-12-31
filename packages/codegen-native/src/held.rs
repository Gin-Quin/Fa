//! Which locals own a value where the generator writes: `design/native-code.md`, section 5.
//!
//! The validator follows the same paths before it accepts a program: nothing reads a local whose
//! value moved away, and a loop finds again at each round what it needs.

use fa_ir::{Block, LocalId, Operand, Statement};

/// What the paths to a point of the function leave in a local.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
	Value,
	Nothing,
	/// Only some of these paths leave a value, or a part of it.
	Unknown,
}

/// What each local holds at a point of the function.
#[derive(Clone)]
pub struct Holdings(Vec<Held>);

impl Holdings {
	/// Before any declaration. A local that this does not follow always counts as a value.
	pub fn new(locals: usize) -> Self {
		Self(vec![Held::Value; locals])
	}

	pub fn of(&self, local: LocalId) -> Held {
		self.0[local.index()]
	}

	pub fn set(&mut self, local: LocalId, held: Held) {
		self.0[local.index()] = held;
	}

	/// Keeps what is also true on another path to the same point.
	fn meet(&mut self, other: &Self) {
		for (held, other) in self.0.iter_mut().zip(&other.0) {
			if held != other {
				*held = Held::Unknown;
			}
		}
	}

	/// Keeps what is true at the start of every round of a loop.
	pub fn enter_loop(&mut self, body: &Block) {
		for statement in body.all_statements() {
			match statement {
				Statement::Assign { place, .. } => self.change(place.local, Held::Nothing),
				Statement::Drop { local, .. } => self.change(*local, Held::Value),
				_ => {}
			}
			for operand in statement.inputs() {
				if let Operand::Move(place) = operand {
					self.change(place.local, Held::Value);
				}
			}
		}
	}

	/// A round can replace this, where the local still has it.
	fn change(&mut self, local: LocalId, replaced: Held) {
		if self.of(local) == replaced {
			self.set(local, Held::Unknown);
		}
	}
}

/// Adds a path to those that meet at a point. No path reaches it yet when it knows nothing.
pub fn arrive(point: &mut Option<Holdings>, path: &Holdings) {
	match point {
		Some(point) => point.meet(path),
		None => *point = Some(path.clone()),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_point_knows_what_all_its_paths_know() {
		let locals = [0, 1, 2].map(LocalId);
		let mut first = Holdings::new(3);
		first.set(locals[0], Held::Nothing);
		let mut second = first.clone();
		second.set(locals[1], Held::Nothing);
		let mut point = None;
		arrive(&mut point, &first);
		arrive(&mut point, &second);
		let point = point.expect("two paths");
		let held = locals.map(|local| point.of(local));
		assert_eq!(held, [Held::Nothing, Held::Unknown, Held::Value]);
	}
}
