//! The inferred effects of functions that call each other. One of them repeats its passes until
//! none finds more. The others take part in them and are checked again afterwards.

use std::collections::HashMap;

use fa_parser::Name;

use super::recursion::EXACT_PASSES;
use super::{ResultState, reaches};
use crate::access::Access;
use crate::check::Checker;
use crate::checked::FunctionId;

#[derive(Default)]
pub(crate) struct Cycles {
	/// The group of each declaration on a cycle, which only the calls of a whole check tell.
	groups: HashMap<Name, Name>,
	active: Vec<Cycle>,
	assumed: Vec<Assumed>,
}

struct Cycle {
	group: Option<Name>,
	members: Vec<usize>,
	pass: usize,
	stable: bool,
}

/// What a function was known to change when a call read it before the end of its check.
struct Assumed {
	function: usize,
	caller: usize,
	access: Access,
}

impl Checker<'_> {
	pub(super) fn check_recursive(&mut self, function: usize) {
		let entry = &self.functions[function];
		let cycles = &self.callbacks.cycles;
		let group = cycles.groups.get(&entry.declaration).copied();
		let infers = matches!(entry.result, ResultState::Known(_))
			&& (entry.signature.as_ref()).is_some_and(|signature| {
				signature.start.access.infer
					&& (group.is_some() || self.mentions(signature.body, entry.name))
			});
		if !infers {
			return self.check_body(function);
		}
		let active =
			(cycles.active.iter()).position(|cycle| group.is_some() && cycle.group == group);
		if let Some(position) = active {
			let pass = cycles.active[position].pass;
			let stable = self.rehearse(|checker| checker.function_pass(function, pass));
			let cycle = &mut self.callbacks.cycles.active[position];
			cycle.stable &= stable;
			cycle.members.push(function);
			return;
		}
		let position = cycles.active.len();
		self.callbacks.cycles.active.push(Cycle {
			group,
			members: Vec::new(),
			pass: 0,
			stable: false,
		});
		while !self.callbacks.cycles.active[position].stable {
			let cycle = &mut self.callbacks.cycles.active[position];
			cycle.stable = true;
			let pass = cycle.pass;
			let stable = self.rehearse(|checker| checker.function_pass(function, pass));
			self.release_members(position);
			let cycle = &mut self.callbacks.cycles.active[position];
			cycle.stable &= stable;
			cycle.pass += 1;
		}
		self.check_body(function);
		self.release_members(position);
		self.callbacks.cycles.active.pop();
	}

	fn release_members(&mut self, position: usize) {
		for member in self.callbacks.cycles.active[position].members.drain(..) {
			self.functions[member].is_checked = false;
		}
	}

	/// Whether the pass finds no more than its recursive calls assumed.
	fn function_pass(&mut self, function: usize, pass: usize) -> bool {
		let entry = &self.functions[function];
		let errors = entry.errors;
		let Some(signature) = &entry.signature else {
			return true;
		};
		let assumed = signature.contract.access.clone();
		self.check_body(function);
		let entry = &mut self.functions[function];
		entry.checked = None;
		entry.errors = errors;
		let Some(signature) = &mut entry.signature else {
			return true;
		};
		let access = &mut signature.contract.access;
		**access = access.repeated(&assumed, pass < EXACT_PASSES);
		*access == assumed
	}

	pub(super) fn assume_access(&mut self, function: FunctionId) {
		let function = function.0 as usize;
		let entry = &self.functions[function];
		if entry.is_checked
			&& entry.checked.is_none()
			&& self.loops.rehearsing.is_none()
			&& let Some(caller) = self.caller
			&& let Some(signature) = &entry.signature
			&& signature.start.access.infer
		{
			let access = (*signature.contract.access).clone();
			self.callbacks.cycles.assumed.push(Assumed {
				function,
				caller,
				access,
			});
		}
	}

	/// Whether a call missed effects of a cycle, so the program must be checked again.
	pub(super) fn resolve_cycles(&mut self) -> bool {
		let mut changed = false;
		for call in std::mem::take(&mut self.callbacks.cycles.assumed) {
			let functions = &self.functions;
			let entry = &functions[call.function];
			if (entry.signature.as_ref())
				.is_none_or(|signature| call.access.includes(&signature.contract.access))
			{
				continue;
			}
			let group = entry.declaration;
			let members = (0..functions.len()).filter(|&other| {
				other == call.caller
					|| reaches(functions, call.function, other)
						&& reaches(functions, other, call.function)
			});
			let groups = &mut self.callbacks.cycles.groups;
			changed = true;
			for member in members {
				if let Some(other) = groups.insert(functions[member].declaration, group) {
					for value in groups.values_mut().filter(|value| **value == other) {
						*value = group;
					}
				}
			}
		}
		changed
	}
}
