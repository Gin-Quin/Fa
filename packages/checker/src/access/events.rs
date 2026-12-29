//! What the event handlers of the components can change. No type names it: a component can receive
//! any handler, and call it from any function.

use std::collections::BTreeSet;

use fa_parser::SourceSpan;

use super::Effect;
use crate::check::Checker;
use crate::checked::{LocalId, Type};
use crate::codes;
use crate::scopes::{Body, LocalState};
use crate::values::Value;

impl<'tree> Checker<'tree> {
	/// Runs a handler that a component received: it can change each module value, and each place that
	/// a component declares.
	pub(crate) fn events_run(
		&mut self,
		body: &mut Body,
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

	/// Whether the end of this value can end a display: a task, or a `watch` block that started one.
	/// The cleanup functions of its components run then, and change what an event handler can.
	pub(crate) fn can_display(&self, ty: Type) -> bool {
		let can_hold = || self.types.holds_task(ty) || self.types.holds_subscription(ty);
		self.components.display.is_some() && can_hold()
	}

	pub(crate) fn task_ends(&mut self, body: &mut Body, ty: Type, span: SourceSpan) -> Option<()> {
		match self.can_display(ty) {
			true => self.events_run(body, &[], span),
			false => Some(()),
		}
	}

	/// The end of a call or of a statement that took a task out of its place.
	pub(crate) fn replaced_end(&mut self, body: &mut Body, span: SourceSpan) -> Option<()> {
		match std::mem::take(&mut body.ends_task) {
			true => self.events_run(body, &[], span),
			false => Some(()),
		}
	}

	/// The locals of the body from this position end, except those that name a place of another one.
	pub(crate) fn locals_end(
		&mut self,
		body: &mut Body,
		first: usize,
		span: SourceSpan,
	) -> Option<()> {
		self.replaced_end(body, span)?;
		self.some_end(body, first, |_| true, span)
	}

	/// The end of a statement, which held values in locals without a name.
	pub(crate) fn temporaries_end(
		&mut self,
		body: &mut Body,
		first: usize,
		span: SourceSpan,
	) -> Option<()> {
		self.replaced_end(body, span)?;
		self.some_end(body, first, |local| local.name.is_empty(), span)
	}

	fn some_end(
		&mut self,
		body: &mut Body,
		first: usize,
		ends: impl Fn(&LocalState) -> bool,
		span: SourceSpan,
	) -> Option<()> {
		if self.components.display.is_none() {
			return Some(());
		}
		let locals = (0..).map(LocalId).zip(&body.locals).skip(first);
		let owned = locals.filter(|&(id, local)| ends(local) && body.owns(id));
		let mut types = owned.filter_map(|(_, local)| local.value_type);
		match types.any(|ty| self.can_display(ty)) {
			true => self.events_run(body, &[], span),
			false => Some(()),
		}
	}
}
