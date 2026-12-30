//! The elements of a pool have no positions, and nobody writes the one of a slot. What tells two
//! of them apart is the moment when each was added: `add` gives an element that no earlier
//! reference designates. The clock of a body counts its calls of `add`, after those of the code
//! around it.

use super::References;
use crate::access::IndexFacts;
use crate::checked::{ExpressionKind, Index, Integer, LocalId, PathStep, Type};

impl References {
	/// An element that the body adds now.
	pub(crate) fn added(&mut self) -> IndexFacts {
		self.clock += Integer::ONE;
		IndexFacts::added(self.clock, self.clock)
	}

	/// The body of a closure starts among the elements that the code around it knows.
	pub(crate) fn open(&mut self, outer: &Self) {
		self.clock = self.clock.max(outer.clock);
		self.opening = self.clock;
	}

	/// Whether the body itself added this element.
	pub(crate) fn is_added(&self, index: &Index) -> bool {
		(index.position()).is_some_and(|moment| moment.interval.minimum > self.opening)
	}

	/// The step of a path that goes in an element that the body itself added.
	pub(crate) fn own_element(&self, path: &[PathStep]) -> Option<usize> {
		path.iter().position(
			|step| matches!(step, PathStep::Index(ty, index) if ty.is_pool() && self.is_added(index)),
		)
	}

	/// An element of a pool that no `add` tells from the others is in the pool by now.
	pub(crate) fn date(&self, path: &mut [PathStep]) {
		for step in path {
			if let PathStep::Index(Type::Array(id), index) = step
				&& id.is_pool()
				&& index.position().is_none()
			{
				index.facts = IndexFacts::added(-Integer::ONE, self.clock);
			}
		}
	}

	/// The last moment before a round stands for all those of the rounds before it.
	pub(super) fn start_round(&mut self) {
		self.clock += Integer::ONE;
	}

	/// The same path at the start of the next round, from these references. Its elements are older
	/// than those that the round adds, and only this local still names them.
	pub(super) fn age(&self, local: LocalId, path: &mut [PathStep]) {
		for step in path {
			if let PathStep::Index(Type::Array(id), index) = step
				&& id.is_pool()
				&& let Some(added) = index.position()
			{
				let earlier = self.clock - Integer::ONE;
				let first = added.interval.minimum.min(earlier);
				let last = added.interval.maximum.min(self.clock);
				index.facts = IndexFacts::added(first, last);
				index.operand.kind = ExpressionKind::Local(local);
			}
		}
	}
}
