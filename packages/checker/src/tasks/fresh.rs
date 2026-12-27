//! A task is fresh when the code that awaits it made it and cannot have cancelled it: its `await`
//! never fails with `Cancelled`. Any other task was received: other code may have cancelled it.

use crate::check::Checker;
use crate::checked::{Block, Callee, Expression, ExpressionKind, FunctionId, LocalId, Type};
use crate::scopes::{Body, LocalKind};

impl Checker<'_> {
	/// Whether no other code can have cancelled a task that the value holds.
	pub(crate) fn is_fresh(&self, body: &Body, value: &Expression) -> bool {
		if !self.types.holds_task(value.value_type)
			|| body
				.fresh_values
				.contains(&(value.span.start, value.span.end))
		{
			return true;
		}
		let last = |block: &Block| {
			let result = block.result.as_ref();
			result.is_none_or(|result| self.is_fresh(body, result))
		};
		match &value.kind {
			ExpressionKind::Start(_) => true,
			ExpressionKind::Local(local) => self.holds_fresh(body, *local),
			ExpressionKind::Call {
				callee: Callee::Function(function),
				..
			} => self.returns_fresh(*function),
			ExpressionKind::IndirectCall { callee, .. } => match &callee.kind {
				ExpressionKind::Local(local) => matches!(
					body.closure(*local).map(|closure| &closure.kind),
					Some(ExpressionKind::Closure(function, _)) if self.returns_fresh(*function)
				),
				_ => false,
			},
			ExpressionKind::Array(items) => items.iter().all(|item| self.is_fresh(body, item)),
			ExpressionKind::Do(block) | ExpressionKind::Sequence(block) => last(block),
			ExpressionKind::If {
				then_block,
				else_block,
				..
			} => last(then_block) && else_block.as_ref().is_none_or(last),
			ExpressionKind::Catch {
				body: block,
				handler,
				..
			} => last(block) && last(handler),
			ExpressionKind::Fallback { left, right } => {
				self.is_fresh(body, left) && self.is_fresh(body, right)
			}
			ExpressionKind::Loop { body: block } => {
				!block.any_break(&mut |value| !self.is_fresh(body, value))
			}
			// The task of an optional value.
			ExpressionKind::Field { object, .. }
				if matches!(object.value_type, Type::Tagged(_)) =>
			{
				self.is_fresh(body, object)
			}
			ExpressionKind::Tag(_, Some(value))
			| ExpressionKind::ObjectAlternative(_, value)
			| ExpressionKind::Await(value) => self.is_fresh(body, value),
			_ => false,
		}
	}

	/// Notes whether the value of a block or of a `break` is fresh, before its scope closes.
	pub(crate) fn keep_fresh(&self, body: &mut Body, value: &Expression) {
		if self.types.holds_task(value.value_type) {
			let span = (value.span.start, value.span.end);
			body.fresh_values.remove(&span);
			if self.is_fresh(body, value) {
				body.fresh_values.insert(span);
			}
		}
	}

	fn returns_fresh(&self, function: FunctionId) -> bool {
		// The functions of a loop rehearsal have no entry.
		let entry = self.functions.get(function.0 as usize);
		let checked = entry.and_then(|entry| entry.checked.as_ref());
		checked.is_some_and(|checked| checked.body.gives_fresh)
	}

	/// Whether every task that the body gives is fresh. The block ends it.
	pub(crate) fn gives_fresh(&self, body: &Body, block: &Block) -> bool {
		let result = block.result.as_ref();
		!body.returns_received && result.is_none_or(|result| self.is_fresh(body, result))
	}

	pub(crate) fn holds_fresh(&self, body: &Body, local: LocalId) -> bool {
		body.facts.is_fresh(local)
	}

	/// The local now holds this value. A variable can hold any task, but a collection only gets
	/// those that are stored in it.
	pub(crate) fn hold_task(&self, body: &mut Body, local: LocalId, value: &Expression) {
		let Some(ty) = body.local(local).and_then(|state| state.value_type) else {
			return;
		};
		if self.types.holds_task(ty) {
			let state = &body.locals[local.0 as usize];
			let is_variable =
				state.kind == LocalKind::Mutable && !matches!(ty, Type::Array(_) | Type::Table(_));
			let is_shared = state.is_module_value && self.is_named_by_functions(&state.name);
			let is_fresh = !is_variable && !is_shared && self.is_fresh(body, value);
			body.facts.set_fresh(local, is_fresh);
		}
	}
}
