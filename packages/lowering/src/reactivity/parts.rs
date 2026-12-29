//! The parts of the places that can have a source.

use std::cmp::max;

use fa_ir::{LocalId, Operand, SourceStep, Type};

/// A place or a part of it, from the local that has the source.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Part {
	pub root: LocalId,
	pub steps: Vec<SourceStep>,
	pub reach: Reach,
	/// Whether the steps lead to the part itself, and not to something that contains it.
	pub is_exact: bool,
}

/// Where a part is among the `state` fields of the types on its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Reach {
	/// Neither in one, nor around one.
	Beside,
	Around,
	Inside,
}

impl Part {
	pub fn of(root: LocalId) -> Self {
		Self {
			root,
			steps: Vec::new(),
			reach: Reach::Beside,
			is_exact: true,
		}
	}

	/// Something in this place.
	pub fn within(root: LocalId) -> Self {
		Self {
			is_exact: false,
			..Self::of(root)
		}
	}

	pub fn contains(&self, other: &Self) -> bool {
		self.root == other.root && other.steps.starts_with(&self.steps)
	}

	pub fn push(&mut self, step: SourceStep) {
		if self.is_exact {
			self.steps.push(step);
		}
	}

	/// The part of this one that a name of it leads to.
	pub fn join(&self, named: &Self) -> Self {
		let mut part = self.clone();
		if self.reach == Reach::Around {
			part.reach = named.reach;
		}
		if self.is_exact {
			part.steps.extend(named.steps.iter().cloned());
			part.is_exact = named.is_exact;
		}
		part
	}

	/// What leads to this part from another one that contains it, for a function that does not see
	/// the locals of this one.
	pub fn below(mut self, owner: &Self) -> Self {
		let is_below = owner.is_exact && owner.contains(&self);
		let steps = match is_below {
			true => self.steps.split_off(owner.steps.len()),
			false => Vec::new(),
		};
		let is_fixed = |step: &SourceStep| !matches!(step, SourceStep::Item(Operand::Place(_)));
		self.is_exact &= is_below && steps.iter().all(is_fixed);
		self.steps = steps.into_iter().take_while(is_fixed).collect();
		self
	}

	/// What contains both parts of one place.
	pub fn common(mut self, other: &Self) -> Self {
		let steps = self.steps.iter().zip(&other.steps);
		let count = steps.take_while(|(first, second)| first == second).count();
		self.is_exact &= other.is_exact && self.steps == other.steps;
		self.steps.truncate(count);
		self.reach = max(self.reach, other.reach);
		self
	}

	/// A part of this collection or of this value which is no place.
	pub fn with(&self, steps: impl IntoIterator<Item = SourceStep>) -> Self {
		let mut part = self.clone();
		for step in steps {
			if step == SourceStep::Length && part.reach == Reach::Around {
				part.reach = Reach::Beside;
			}
			part.push(step);
		}
		part
	}

	/// The items of this collection, or the one with this name when there is one.
	pub fn item(&self, item: Option<Operand>) -> Self {
		let mut part = self.with([SourceStep::Items]);
		match item {
			Some(item) => part.push(SourceStep::Item(item)),
			None => part.is_exact = false,
		}
		part
	}

	/// The same part for a reader that sees it in another type. The type can hide which fields are
	/// `state` fields, so all of them count.
	pub fn seen_as(mut self, given: &Type, seen: &Type) -> Self {
		if self.reach == Reach::Around && !seen.has_states_of(given) {
			self.reach = Reach::Inside;
		}
		self
	}
}
