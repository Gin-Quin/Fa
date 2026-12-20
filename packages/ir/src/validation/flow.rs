use std::collections::HashSet;
use std::mem;

use crate::{Label, LocalId};

type Assigned = HashSet<LocalId>;

#[derive(Default)]
pub(super) struct Flow {
	scope: Vec<LocalId>,
	parents: Vec<Parent>,
	assigned: Assigned,
	exited: bool,
}

struct Parent {
	scope_length: usize,
	exited: bool,
	control: Control,
	paths: Option<Assigned>,
}

enum Control {
	Branch(Assigned),
	Loop(Label),
}

// None represents no incoming path, so it imposes no assignment requirements.
fn merge(paths: &mut Option<Assigned>, incoming: &Assigned) {
	if let Some(common) = paths {
		common.retain(|local| incoming.contains(local));
	} else {
		*paths = Some(incoming.clone());
	}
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

	pub fn completes(&self) -> bool {
		!self.exited
	}

	pub fn exit(&mut self) {
		self.exited = true;
	}

	fn enter(&mut self, control: Control) {
		self.parents.push(Parent {
			scope_length: self.scope.len(),
			exited: mem::take(&mut self.exited),
			control,
			paths: None,
		});
	}

	pub fn branch(&mut self) {
		self.enter(Control::Branch(self.assigned.clone()));
	}

	pub fn other_branch(&mut self) {
		if let Some(parent) = self.parents.last_mut()
			&& let Control::Branch(before) = &mut parent.control
		{
			self.scope.truncate(parent.scope_length);
			let after = mem::replace(&mut self.assigned, mem::take(before));
			parent.paths = (!self.exited).then_some(after);
			self.exited = false;
		}
	}

	pub fn start_loop(&mut self, label: Label) {
		self.enter(Control::Loop(label));
	}

	pub fn jump(&mut self, target: Label, is_break: bool) -> bool {
		self.exit();
		for parent in self.parents.iter_mut().rev() {
			if let Control::Loop(label) = parent.control
				&& label == target
			{
				if is_break {
					merge(&mut parent.paths, &self.assigned);
				}
				return true;
			}
		}
		false
	}

	pub fn end(&mut self) {
		let Some(mut parent) = self.parents.pop() else {
			return;
		};
		self.scope.truncate(parent.scope_length);
		if matches!(parent.control, Control::Branch(_)) && !self.exited {
			merge(&mut parent.paths, &self.assigned);
		}
		self.exited = parent.exited || parent.paths.is_none();
		if let Some(assigned) = parent.paths {
			self.assigned = assigned;
		}
	}
}
