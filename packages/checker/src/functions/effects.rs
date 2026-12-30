//! A non-stored callback may do more than the receiving parameter's type
//! promises. Check the receiver again with the actual mutation paths. This
//! checks the uses *inside* the receiver as well as exporting the effects
//! to callers, including through forwarding. The original declaration is
//! always checked independently. Its callers need no access to its body.

use std::collections::HashSet;

use fa_parser::{Name, SourceSpan};

use super::cycles::Cycles;
use super::{DefaultArgument, FunctionEntry, Signature};
use crate::check::Checker;
use crate::checked::{FunctionId, Type};
use crate::codes::RECURSIVE_CALLBACK;
use crate::identity::identity;
use crate::values::Value;

/// A call can forward its own callback through an unfinished body. Start
/// with a loan and check that assumption once every use has been seen.
/// Replay a failed assumption with the known storage or mutation rule.
#[derive(Default)]
pub(crate) struct Callbacks {
	stored: HashSet<(Name, usize)>,
	pending: Vec<(FunctionId, usize)>,
	rejected: HashSet<(usize, usize)>,
	calls: Vec<CallbackCall>,
	pub(super) cycles: Cycles,
}

struct CallbackCall {
	caller: usize,
	receiver: FunctionId,
	specialized: FunctionId,
	positions: Vec<usize>,
	span: SourceSpan,
}

impl Checker<'_> {
	pub(crate) fn resolve_callbacks(&mut self) -> bool {
		let mut changed = self.resolve_cycles();
		for (id, position) in self.callbacks.pending.drain(..) {
			let entry = &self.functions[id.0 as usize];
			if let Some(checked) = &entry.checked
				&& !checked.body.locals[position].direct_function
			{
				changed |= self.callbacks.stored.insert((entry.declaration, position));
			}
		}
		// The module loan can be made after a recursive call, or in a
		// different member of the group. Consult the complete summaries.
		let storage_changed = changed;
		for call in std::mem::take(&mut self.callbacks.calls) {
			let receiver = call.receiver.0 as usize;
			if !storage_changed
				&& let Some(signature) = &self.functions[call.specialized.0 as usize].signature
				&& call
					.positions
					.iter()
					.any(|&p| signature.contract.access.lends_module(p))
			{
				self.functions[call.caller].needs_program = true;
				// The caller names the specialized function: this is no cycle of the graph.
				if receiver == call.caller || self.reaches(receiver, call.caller) {
					changed |= self
						.callbacks
						.rejected
						.insert((call.span.start, call.span.end));
				}
			}
		}
		changed
	}

	pub(super) fn borrows_argument(&mut self, function: FunctionId, position: usize) -> bool {
		let entry = &self.functions[function.0 as usize];
		if !entry
			.signature
			.as_ref()
			.is_some_and(|s| s.forward.is_none())
		{
			return false;
		}
		if let Some(checked) = &entry.checked {
			return checked
				.body
				.locals
				.get(position)
				.is_some_and(|p| p.direct_function);
		}
		if entry.is_checked
			&& entry
				.parameters()
				.get(position)
				.is_some_and(|p| p.direct_function)
			&& !self
				.callbacks
				.stored
				.contains(&(entry.declaration, position))
		{
			self.callbacks.pending.push((function, position));
			return true;
		}
		false
	}

	pub(super) fn with_callback_effects(
		&mut self,
		function: FunctionId,
		values: &[Value],
		span: SourceSpan,
	) -> Option<FunctionId> {
		self.with_callback_types(
			function,
			values.iter().map(Value::value_type).enumerate(),
			span,
		)
	}

	pub(super) fn with_callback_types(
		&mut self,
		function: FunctionId,
		types: impl Iterator<Item = (usize, Type)>,
		span: SourceSpan,
	) -> Option<FunctionId> {
		let mut changes = Vec::new();
		for (position, argument) in types {
			let Type::Function(actual) = argument else {
				continue;
			};
			if !self.borrows_argument(function, position) {
				continue;
			}
			let Some(Type::Function(expected)) = self.functions[function.0 as usize]
				.parameters()
				.get(position)
				.and_then(|param| param.value_type)
			else {
				continue;
			};
			if actual == expected {
				continue;
			}
			let mut signature = self.types.function(expected).clone();
			if signature
				.contract
				.access
				.include_changes(&self.types.function(actual).contract.access)
			{
				// Keep the receiver's error type. Extra errors pass through it.
				changes.push((position, self.add_signature(signature)));
			}
		}
		if changes.is_empty() {
			return Some(function);
		}
		if self.callbacks.rejected.contains(&(span.start, span.end)) {
			self.error(RECURSIVE_CALLBACK,
				"This recursive call can give a mutable module value to the callback. Declare its changes in the callback parameter type", span);
			return None;
		}
		let positions = changes.iter().map(|&(i, _)| i).collect();
		let key = (function, changes);
		let target = if let Some(&known) = self.generics.effect_instances.get(&key) {
			known
		} else {
			self.nested(span, 1, |checker| checker.effect_instance(key, span))?
		};
		self.record_call(target, span)?;
		if let Some(caller) = self.caller
			&& self.loops.rehearsing.is_none()
		{
			self.callbacks.calls.push(CallbackCall {
				caller,
				receiver: function,
				specialized: target,
				positions,
				span,
			});
		}
		Some(target)
	}

	fn effect_instance(
		&mut self,
		key: (FunctionId, Vec<(usize, Type)>),
		span: SourceSpan,
	) -> Option<FunctionId> {
		let (function, changes) = &key;
		let index = function.0 as usize;
		let original = &self.functions[index];
		let signature = original.signature.as_ref()?;
		let mut start = signature.start.clone();
		start.access.infer = true;
		for &(i, ty) in changes {
			start.locals[i].value_type = Some(ty);
		}
		let mut copy = Signature {
			start,
			variadic: signature.variadic,
			parameter_nodes: signature.parameter_nodes,
			forward: None,
			outside: None,
			defaults: signature.defaults.clone(),
			contract: signature.contract.clone(),
			condition: None,
			errors: signature.errors,
			body: signature.body,
		};
		let changed = changes.iter();
		let changed = changed.map(|&(position, ty)| (position, self.types.identity(ty)));
		let identity = identity((original.identity, changed.collect::<Vec<_>>()));
		let is_library = (self.modules).is_library(self.modules.file_of(original.scope));
		let mut entry = FunctionEntry {
			name: original.name,
			identity,
			declaration: original.declaration,
			scope: original.scope,
			owner: original.owner,
			is_predicate: original.is_predicate,
			signature: None,
			result: original.result,
			errors: original.errors,
			is_inferred: false,
			is_checked: false,
			callees: Vec::new(),
			checked: None,
			file: None,
			infers: original.infers,
			declared_contract: 0,
			warnings: Vec::new(),
			needs_program: false,
			asked_at: is_library.then(|| self.asked_at(span)),
		};
		if let Some(id) = copy
			.defaults
			.iter()
			.find_map(DefaultArgument::implementation)
		{
			let original = self.functions[id.0 as usize].checked.as_ref()?;
			let original = original.clone();
			let helper = self.producing(identity, |checker| {
				checker.generated_function(
					"pattern",
					original.span,
					original.parameter_count,
					original.result,
					original.body,
				)
			});
			DefaultArgument::redirect(&mut copy.defaults, helper);
		}
		entry.signature = Some(copy);
		let position = self.functions.len();
		let instance = FunctionId(position as u32);
		self.generics.effect_instances.insert(key, instance);
		self.inherit_bindings(index, position);
		self.functions.push(entry);
		self.check_function(position);
		Some(instance)
	}
}
