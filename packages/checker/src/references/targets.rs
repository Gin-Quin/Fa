//! A mutable reference can select different fields, keys or slices on
//! different paths. Keep each choice intact, including after a new alias
//! freezes the result of a branch.

use std::rc::Rc;

use super::{Designation, Reference, view_extent};
use crate::checked::{ExpressionKind, FieldPath, LocalId, PathStep};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Target {
	pub path: FieldPath,
	/// The deepest edge whose storage a replacement may destroy.
	pub owning_edge: Option<usize>,
	/// A loop following recursive children can reach any descendant.
	pub descendants: bool,
}

impl Target {
	pub fn new(path: FieldPath, owning_edge: Option<usize>) -> Self {
		Self {
			path,
			owning_edge,
			descendants: false,
		}
	}

	pub fn extend(&self, local: LocalId, path: &[PathStep]) -> FieldPath {
		let mut full = self.path.clone();
		if self.descendants {
			return full;
		}
		// An item of a view is an item of the same collection. The view
		// does not add another owning edge. Translate into owner coordinates.
		if let Some(PathStep::Index(ty, index)) = path.first()
			&& matches!(full.last(), Some(PathStep::View(..)))
		{
			let mut index = index.clone();
			while let Some(PathStep::View(_, bounds)) = full.last() {
				index.shift(view_extent(bounds).map(|(start, _)| start));
				index.operand.kind = match (view_extent(bounds), &index.operand.kind) {
					(Some((first, _)), ExpressionKind::Integer(i)) => {
						ExpressionKind::Integer(first + *i)
					}
					_ => ExpressionKind::Local(local),
				};
				full.pop();
			}
			full.push(PathStep::Index(*ty, index));
			full.extend_from_slice(&path[1..]);
		} else {
			full.extend_from_slice(path);
		}
		full
	}

	fn same_site(&self, other: &Self) -> bool {
		self.owning_edge == other.owning_edge
			&& self.path.len() == other.path.len()
			&& self
				.path
				.iter()
				.zip(&other.path)
				.all(|(a, b)| match (a, b) {
					(PathStep::Index(ta, a), PathStep::Index(tb, b)) => {
						ta == tb
							&& a.operand.span == b.operand.span
							&& !crate::tables::different_keys(a.key(), b.key())
					}
					(PathStep::View(ta, a), PathStep::View(tb, b)) => {
						ta == tb && a.span == b.span && view_extent(a) == view_extent(b)
					}
					_ => a == b,
				})
	}

	fn widen(&mut self, other: &Self) -> bool {
		let mut changed = !self.descendants && other.descendants;
		self.descendants |= other.descendants;
		for (a, b) in self.path.iter_mut().zip(&other.path) {
			if let (PathStep::Index(_, a), PathStep::Index(_, b)) = (a, b) {
				let before = a.facts.clone();
				a.facts.widen(&b.facts);
				changed |= before != a.facts;
			}
		}
		changed
	}

	/// Whether an element of a pool is on the way.
	pub(super) fn has_moment(&self) -> bool {
		(self.path.iter()).any(|step| matches!(step, PathStep::Index(ty, _) if ty.is_pool()))
	}

	fn includes(&self, other: &Self) -> bool {
		self == other || self.descendants && other.path.starts_with(&self.path)
	}
}

impl Reference {
	/// Whether two references that can designate several places selected them separately.
	pub(super) fn chooses_apart(&self, other: &Self) -> bool {
		self.targets.len() > 1 && !Rc::ptr_eq(&self.targets, &other.targets)
	}

	/// The set is nonempty even for an absent selection. In that case the
	/// last target still identifies its owner for a later `reuse`.
	pub(super) fn join_targets(&mut self, other: &Self, back_edge: bool) -> bool {
		if !self.mutable || other.designation == Designation::Absent {
			return false;
		}
		// Nothing tells which place is selected now, even when each side has the same ones.
		if self.chooses_apart(other) {
			self.targets = Rc::new(self.targets.to_vec());
		}
		if self.designation == Designation::Absent {
			// Each round selects again, so the next one starts with a choice of its own.
			self.targets = match back_edge {
				true => Rc::new(other.targets.to_vec()),
				false => other.targets.clone(),
			};
			return true;
		}
		let mut changed = false;
		for next in other.targets.iter() {
			if self.targets.iter().any(|target| target.includes(next)) {
				continue;
			}
			if back_edge
				&& let Some(target) = Rc::make_mut(&mut self.targets)
					.iter_mut()
					.find(|t| t.same_site(next))
			{
				changed |= target.widen(next);
				continue;
			}
			let mut next = next.clone();
			// A repeated extension of an already selected place would
			// otherwise add one child for each rehearsal of the loop.
			if back_edge
				&& self.targets.iter().any(|target| {
					next.path.len() > target.path.len() && next.path.starts_with(&target.path)
				}) {
				next.descendants = true;
			}
			Rc::make_mut(&mut self.targets).push(next);
			changed = true;
		}
		changed
	}
}
