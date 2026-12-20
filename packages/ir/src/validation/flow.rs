use std::collections::HashSet;
use std::mem;

use crate::{Label, LocalId};

type Assigned = HashSet<LocalId>;

/// The state at the current statement of the walk: the locals in scope, the locals that every path
/// to here assigned, and whether any path reaches here at all.
#[derive(Default)]
pub(super) struct Flow {
	scope: Vec<LocalId>,
	parents: Vec<Parent>,
	assigned: Assigned,
	/// The code after this point is never reached: a jump or a return came before it.
	unreachable: bool,
}

/// An `if` or a `loop` whose blocks the walk is inside.
struct Parent {
	scope_length: usize,
	/// Whether the `if` or the `loop` itself was never reached.
	unreachable_before: bool,
	control: Control,
}

enum Control {
	Branch {
		/// The locals assigned before the `if`, which is the state at the start of each block.
		before: Assigned,
		/// The locals assigned at the end of the `then` block, `None` when it never completes.
		after_then: Option<Assigned>,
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
		common.retain(|local| incoming.contains(local));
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
	}

	pub fn in_scope(&self, local: LocalId) -> bool {
		self.scope.contains(&local)
	}

	pub fn assigned(&self, local: LocalId) -> bool {
		self.assigned.contains(&local)
	}

	pub fn is_reachable(&self) -> bool {
		!self.unreachable
	}

	pub fn return_from_function(&mut self) {
		self.unreachable = true;
	}

	fn enter(&mut self, control: Control) {
		self.parents.push(Parent {
			scope_length: self.scope.len(),
			unreachable_before: mem::take(&mut self.unreachable),
			control,
		});
	}

	pub fn start_if(&mut self) {
		self.enter(Control::Branch {
			before: self.assigned.clone(),
			after_then: None,
		});
	}

	pub fn start_else(&mut self) {
		if let Some(Parent {
			scope_length,
			control: Control::Branch { before, after_then },
			..
		}) = self.parents.last_mut()
		{
			self.scope.truncate(*scope_length);
			let at_then_end = mem::replace(&mut self.assigned, mem::take(before));
			*after_then = (!self.unreachable).then_some(at_then_end);
			self.unreachable = false;
		}
	}

	pub fn start_loop(&mut self, label: Label) {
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

	/// Whether a loop with this label encloses the `continue`. The next round starts with at least
	/// the locals assigned before the loop, so the state at a `continue` is not needed.
	pub fn continue_loop(&mut self, target: Label) -> bool {
		self.unreachable = true;
		enclosing_loop(&mut self.parents, target).is_some()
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
			Control::Loop { at_breaks, .. } => at_breaks,
		};
		self.unreachable = parent.unreachable_before || after.is_none();
		if let Some(assigned) = after {
			self.assigned = assigned;
		}
	}
}
