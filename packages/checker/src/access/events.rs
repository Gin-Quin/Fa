//! What the event handlers of the components can change. No type names it: a component can receive
//! any handler, and call it from any function.

use std::collections::BTreeSet;

use fa_parser::SourceSpan;

use super::Effect;
use crate::check::Checker;
use crate::checked::LocalId;
use crate::codes;
use crate::scopes::Body;
use crate::values::Value;

impl<'tree> Checker<'tree> {
	/// Runs a handler that a component received: it can change each module value, and each place that
	/// a component declares.
	pub(crate) fn events_run(
		&mut self,
		body: &mut Body<'tree>,
		arguments: &[Value],
		span: SourceSpan,
	) -> Option<()> {
		let named = body.modules.iter().map(|&(local, _)| local);
		let own = (0..body.locals.len() as u32).map(LocalId);
		let own = own.filter(|&local| body.locals[local.0 as usize].in_component);
		let places: BTreeSet<_> = named.chain(own).collect();
		for local in places {
			let is_computed = body.derived.contains_key(&local);
			if !is_computed && !body.locals[local.0 as usize].kind.is_mutable() {
				continue;
			}
			if (body.iterations.iter()).any(|iteration| iteration.root == local) {
				let message = "This function can change the collection while the loop reads it. Iterate over a copy (`for item in copy items`)";
				self.error(codes::ITERATION_WRITE, message, span);
				return None;
			}
			let borrowed = arguments.iter().find(|argument| {
				!self.is_copied(argument.value_type())
					&& body.supplies(&self.types, argument, local, &[Vec::new()])
			});
			if let Some(argument) = borrowed {
				let message = "This function can change the value while it uses it. Give a copy (`copy value`)";
				self.error(codes::ARGUMENT_ALIAS, message, argument.span());
				return None;
			}
			self.forget(body, local, span)?;
		}
		self.cover_effect(body, Effect::events(), span)
	}
}
