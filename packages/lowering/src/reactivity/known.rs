//! What is certain at a point of a function, whatever the path that led there.

use std::collections::BTreeSet;

use fa_ir::{Block, LocalId, Operand, SourceStep, Statement};

use super::parts::Part;

#[derive(Clone, Default)]
pub(super) struct Known {
	/// The parts that the code has already read.
	read: Vec<Part>,
	/// The locals that may hold no value.
	empty: BTreeSet<LocalId>,
}

impl Known {
	pub fn has_read(&self, part: &Part) -> bool {
		self.read.iter().any(|read| read.contains(part))
	}

	pub fn read(&mut self, part: Part) {
		self.read.push(part);
	}

	pub fn is_empty(&self, local: LocalId) -> bool {
		self.empty.contains(&local)
	}

	/// Goes past a statement that holds no block.
	pub fn pass(&mut self, statement: &Statement) {
		self.forget(statement);
		let filled = match statement {
			Statement::Declare {
				local,
				value: Some(_),
			} => *local,
			Statement::Assign { place, .. } if place.path.is_empty() => place.local,
			_ => return,
		};
		self.empty.remove(&filled);
	}

	/// Goes to a point that the code can reach again, or leave, anywhere in the block.
	pub fn pass_any(&mut self, block: &Block) {
		block
			.all_statements()
			.for_each(|statement| self.forget(statement));
	}

	fn forget(&mut self, statement: &Statement) {
		for input in statement.inputs() {
			if let Operand::Move(place) = input
				&& place.path.is_empty()
			{
				self.empty.insert(place.local);
			}
		}
		let names = |part: &Part, local| {
			let mut steps = part.steps.iter();
			steps.any(
				|step| matches!(step, SourceStep::Item(Operand::Place(item)) if item.local == local),
			)
		};
		match statement {
			Statement::Assign { place, .. } => self.read.retain(|part| !names(part, place.local)),
			Statement::Declare { local, value } => {
				self.read
					.retain(|part| part.root != *local && !names(part, *local));
				if value.is_none() {
					self.empty.insert(*local);
				}
			}
			Statement::Borrow { local, .. }
			| Statement::Reborrow { local, .. }
			| Statement::Resolve { local, .. }
			| Statement::ClearReference(local) => {
				self.read
					.retain(|part| part.root != *local && !names(part, *local));
			}
			Statement::Drop { local, .. } => {
				self.empty.insert(*local);
			}
			_ => {}
		}
	}

	/// What two paths have in common where they meet. None is a path that does not get there.
	pub fn meet(left: Option<Self>, right: Option<Self>) -> Option<Self> {
		match (left, right) {
			(Some(mut left), Some(mut right)) => {
				left.read.retain(|part| right.has_read(part));
				left.empty.append(&mut right.empty);
				Some(left)
			}
			(left, right) => left.or(right),
		}
	}
}
