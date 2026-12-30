//! The aliases of an enclosing body, as a closure sees them.

use std::rc::Rc;

use super::targets::Target;
use super::{Designation, Reference, References, Way};
use crate::check::Checker;
use crate::checked::{ExpressionKind, Index, Integer, LocalId, PathStep, Type};
use crate::intervals::Interval;
use crate::scopes::Body;

impl Checker<'_> {
	/// A loop binding is a place too, although its own body never has to
	/// recheck it: the loop forbids each change that could remove it.
	pub(crate) fn shared_reference(&self, body: &Body, local: LocalId) -> Option<Reference> {
		if let Some(reference) = body.facts.references.known.get(&local) {
			return Some(Reference {
				owner_choice: None,
				invalid: None,
				..reference.clone()
			});
		}
		let (root, paths) = body.expand_paths(&self.types, local, &[]);
		let targets = paths
			.into_iter()
			.map(|path| {
				let edge = self.owning_edge(body, root, &path);
				Target::new(path, edge)
			})
			.collect();
		(root != local).then_some(Reference {
			root,
			targets: Rc::new(targets),
			owner_choice: None,
			storage: body.local(local)?.value_type?,
			designation: Designation::Present,
			mutable: false,
			invalid: None,
			way: Way::Known,
		})
	}
}

impl Reference {
	pub(crate) fn root(&self) -> LocalId {
		self.root
	}

	/// A place that holds no `none` is only absent when the lookup found
	/// nothing. A test of that stays true, whatever is written afterwards.
	pub(crate) fn stays_present(&self, body: &Body, local: LocalId) -> bool {
		self.designation != Designation::Present
			&& !self.storage.may_be_none()
			&& body
				.facts
				.read(local)
				.is_some_and(|side| side.interval.minimum > Integer::ZERO)
	}

	pub(crate) fn share(mut self, body: &mut Body, alias: LocalId, root: LocalId) {
		self.root = root;
		self.way = Way::Lost(alias);
		for target in Rc::make_mut(&mut self.targets) {
			detach(&mut target.path, body, alias, |local| {
				body.capture_of(local)
			});
			// The code can run after another `reuse`.
			if self.mutable {
				forget_moments(&mut target.path);
			}
			body.facts.references.date(&mut target.path);
		}
		body.locals[alias.0 as usize].item_of = Some(root);
		body.facts.references.known.insert(alias, self);
	}
}

/// Express a path in another `body` of the same environment. They share the
/// values, but each one numbers its locals: `names` gives those it finds.
pub(crate) fn detach(
	path: &mut [PathStep],
	body: &Body,
	alias: LocalId,
	names: impl Fn(LocalId) -> Option<LocalId>,
) {
	for step in path {
		match step {
			PathStep::Index(Type::Array(id), index) if id.is_pool() => {
				index.operand.kind = ExpressionKind::Local(alias);
			}
			PathStep::Index(_, index) => index.detach(body, alias, &names),
			_ => {}
		}
	}
}

/// Any elements of the pools on the path.
fn forget_moments(path: &mut [PathStep]) {
	for step in path {
		if let PathStep::Index(ty, index) = step
			&& ty.is_pool()
		{
			index.repeated();
		}
	}
}

impl References {
	/// Around this body, its clock says nothing. An element that was known before the body keeps
	/// its moment.
	pub(crate) fn forget_inner(&self, path: &mut [PathStep]) {
		for step in path {
			let is_known = |index: &Index| {
				index.position().is_some_and(|moment| {
					let Interval { minimum, maximum } = moment.interval;
					minimum == maximum && maximum <= self.opening
				})
			};
			if !matches!(step, PathStep::Index(_, index) if is_known(index)) {
				forget_moments(std::slice::from_mut(step));
			}
		}
	}
}
