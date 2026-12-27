use std::mem;

use rustc_hash::FxHashMap;

use crate::{Label, LocalId, Place};

/// A partially moved record still supplies its other fields. A path is
/// missing at a join if *any* incoming path gave up that field.
#[derive(Clone, Default)]
struct Assigned {
	/// One bit for each local.
	roots: Vec<u64>,
	missing: Vec<Place>,
}

/// The word that holds the bit of this local, and the bit.
fn bit(local: LocalId) -> (usize, u64) {
	(local.index() / 64, 1 << (local.index() % 64))
}

impl Assigned {
	fn insert(&mut self, local: LocalId) {
		let (word, bit) = bit(local);
		if self.roots.len() <= word {
			self.roots.resize(word + 1, 0);
		}
		self.roots[word] |= bit;
	}

	fn contains(&self, local: LocalId) -> bool {
		let (word, bit) = bit(local);
		self.roots.get(word).is_some_and(|word| word & bit != 0)
	}

	fn intersect(&mut self, incoming: &Self) -> bool {
		let mut changed = false;
		for (index, word) in self.roots.iter_mut().enumerate() {
			let kept = *word & incoming.roots.get(index).copied().unwrap_or(0);
			changed |= kept != *word;
			*word = kept;
		}
		for field in &incoming.missing {
			if self.contains(field.local) && !self.missing.contains(field) {
				self.missing.push(field.clone());
				changed = true;
			}
		}
		changed
	}

	fn remove(&mut self, id: &LocalId) {
		let (word, bit) = bit(*id);
		if let Some(word) = self.roots.get_mut(word) {
			*word &= !bit;
		}
		self.missing.retain(|place| place.local != *id);
	}
}

/// The state at the current statement of the walk: the locals in scope, the locals that every path
/// to here assigned, and whether any path reaches here at all.
#[derive(Default)]
pub(super) struct Flow {
	scope: Vec<LocalId>,
	parents: Vec<Parent>,
	assigned: Assigned,
	/// The intersection at each loop head, refined when a back edge loses a value.
	entries: FxHashMap<Label, Assigned>,
	changed: bool,
	/// No path reaches the next statement.
	unreachable: bool,
}

/// An `if` or a `loop` whose blocks the walk is inside.
struct Parent {
	scope_length: usize,
	/// Whether the `if` or the `loop` itself was never reached.
	unreachable_before: bool,
	control: Control,
}

/// A handler starts with the locals assigned before the `do` that remain
/// assigned on every failure edge. A failed call does not undo its moves.
enum Control {
	Branch {
		/// The locals assigned before the `if`, which is the state at the start of each block.
		before: Assigned,
		/// The locals assigned at the end of the `then` block, `None` when it never completes.
		after_then: Option<Assigned>,
		/// The error of a `do … catch` while the walk is in its first block.
		error: Option<LocalId>,
	},
	Loop {
		label: Label,
		/// The locals assigned at every `break` of the loop, `None` while no `break` leaves it.
		at_breaks: Option<Assigned>,
	},
}

/// Add a path to a join point: keep the locals every path assigned. `None` is a join point that no
/// path reaches yet, so the first path sets it.
fn merge(paths: &mut Option<Assigned>, incoming: &Assigned) {
	if let Some(common) = paths {
		common.intersect(incoming);
	} else {
		*paths = Some(incoming.clone());
	}
}

/// The `break` states of the innermost enclosing loop that has this label.
fn enclosing_loop(parents: &mut [Parent], target: Label) -> Option<&mut Option<Assigned>> {
	parents
		.iter_mut()
		.rev()
		.find_map(|parent| match &mut parent.control {
			Control::Loop { label, at_breaks } if *label == target => Some(at_breaks),
			_ => None,
		})
}

impl Flow {
	pub fn declare(&mut self, local: LocalId) {
		self.scope.push(local);
		self.assigned.remove(&local);
	}

	pub fn assign(&mut self, local: LocalId) {
		self.assigned.insert(local);
		self.assigned.missing.retain(|place| place.local != local);
	}

	pub fn assign_field(&mut self, target: &Place) {
		self.assigned
			.missing
			.retain(|p| p.local != target.local || !p.path.starts_with(&target.path));
	}

	pub fn take_field(&mut self, field: &Place) {
		self.assigned.missing.push(field.clone());
	}

	pub fn missing(&self, place: &Place, writing: bool) -> bool {
		self.assigned.missing.iter().any(|hole| {
			place.local == hole.local
				&& if writing {
					place.path.len() > hole.path.len() && place.path.starts_with(&hole.path)
				} else {
					place.path.starts_with(&hole.path) || hole.path.starts_with(&place.path)
				}
		})
	}

	pub fn consume(&mut self, local: LocalId) {
		self.assigned.remove(&local);
	}

	pub fn failure(&mut self) {
		for parent in self.parents.iter_mut().rev() {
			if let Control::Branch {
				before,
				error: Some(_),
				..
			} = &mut parent.control
			{
				before.intersect(&self.assigned);
				break;
			}
		}
	}

	/// A pass can only remove assignments from existing loop entries. Stop
	/// when every back edge preserves the assumptions made at its head.
	pub fn restart(&mut self) -> bool {
		if !self.changed {
			return false;
		}
		*self = Self {
			entries: mem::take(&mut self.entries),
			..Self::default()
		};
		true
	}

	pub fn in_scope(&self, local: LocalId) -> bool {
		self.scope.contains(&local)
	}

	pub fn assigned(&self, local: LocalId) -> bool {
		self.assigned.contains(local)
	}

	pub fn is_reachable(&self) -> bool {
		!self.unreachable
	}

	pub fn mark_unreachable(&mut self) {
		self.unreachable = true;
	}

	fn enter(&mut self, control: Control) {
		self.parents.push(Parent {
			scope_length: self.scope.len(),
			unreachable_before: mem::take(&mut self.unreachable),
			control,
		});
	}

	/// Enter an `if`, or a `do … catch` that sends the errors of its first block to `error`.
	pub fn start_branch(&mut self, error: Option<LocalId>) {
		self.enter(Control::Branch {
			before: self.assigned.clone(),
			after_then: None,
			error,
		});
	}

	/// Start the `else` block of an `if` or the handler of a `do … catch`.
	pub fn start_else(&mut self) {
		if let Some(Parent {
			scope_length,
			control: Control::Branch {
				before,
				after_then,
				error,
			},
			..
		}) = self.parents.last_mut()
		{
			self.scope.truncate(*scope_length);
			let at_then_end = mem::replace(&mut self.assigned, mem::take(before));
			*after_then = (!self.unreachable).then_some(at_then_end);
			*error = None;
			self.unreachable = false;
		}
	}

	/// The error of the innermost `do … catch` whose first block holds the current statement.
	pub fn handler(&self) -> Option<LocalId> {
		self.parents
			.iter()
			.rev()
			.find_map(|parent| match parent.control {
				Control::Branch { error, .. } => error,
				Control::Loop { .. } => None,
			})
	}

	pub fn start_loop(&mut self, label: Label) {
		let entry = self
			.entries
			.entry(label)
			.or_insert_with(|| self.assigned.clone());
		self.assigned.intersect(entry);
		self.enter(Control::Loop {
			label,
			at_breaks: None,
		});
	}

	/// Whether a loop with this label encloses the `break`.
	pub fn break_loop(&mut self, target: Label) -> bool {
		self.unreachable = true;
		match enclosing_loop(&mut self.parents, target) {
			Some(at_breaks) => {
				merge(at_breaks, &self.assigned);
				true
			}
			None => false,
		}
	}

	fn back_edge(&mut self, target: Label) {
		if let Some(entry) = self.entries.get_mut(&target) {
			self.changed |= entry.intersect(&self.assigned);
		}
	}

	/// Whether a loop with this label encloses the `continue`.
	pub fn continue_loop(&mut self, target: Label) -> bool {
		let enclosed = enclosing_loop(&mut self.parents, target).is_some();
		if enclosed && !self.unreachable {
			self.back_edge(target);
		}
		self.unreachable = true;
		enclosed
	}

	/// Leave the innermost `if` or `loop`: the code after it is reached from the end of a block of
	/// the `if`, or from a `break` of the loop.
	pub fn end(&mut self) {
		let Some(parent) = self.parents.pop() else {
			return;
		};
		self.scope.truncate(parent.scope_length);
		let after = match parent.control {
			Control::Branch { mut after_then, .. } => {
				if !self.unreachable {
					merge(&mut after_then, &self.assigned);
				}
				after_then
			}
			Control::Loop { label, at_breaks } => {
				if !self.unreachable {
					self.back_edge(label);
				}
				at_breaks
			}
		};
		self.unreachable = parent.unreachable_before || after.is_none();
		if let Some(assigned) = after {
			self.assigned = assigned;
		}
	}
}
