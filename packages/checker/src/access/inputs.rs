//! A conditional in a borrowing position creates a temporary value.
//! It may select a freshly constructed resource, but it may not silently
//! take an existing resource from a place to create that temporary.

use crate::check::Checker;
use crate::checked::{
	Block, Callee, Category, Cleanup, Expression, ExpressionKind, PathStep, Type,
};
use crate::codes;
use crate::iteration::place_root;
use crate::scopes::Body;
use crate::values::Value;

impl Checker<'_> {
	/// A result built for this call and an explicit copy have their own
	/// storage. A literal or a place selected by a conditional would lose
	/// the change. Every arm that produces a value must pass the same test.
	pub(crate) fn fresh_input(&self, body: &Body, expr: &Expression) -> bool {
		let fresh = |result: &Expression| {
			result.value_type == Type::Never || self.fresh_input(body, result)
		};
		let branch = |block: &Block| block.result.as_deref().is_none_or(fresh);
		match &expr.kind {
			ExpressionKind::Copy(_)
			| ExpressionKind::Call {
				callee: Callee::Function(_),
				..
			}
			| ExpressionKind::IndirectCall { .. } => true,
			ExpressionKind::Field { object, field } => {
				fresh(object) && self.mutable_path(&[PathStep::Field(object.value_type, *field)])
			}
			ExpressionKind::Index { array, .. }
				if matches!(array.value_type, Type::Array(_))
					|| matches!(array.value_type, Type::Table(id) if id.is_map()) =>
			{
				fresh(array)
			}
			ExpressionKind::If {
				then_block,
				else_block,
				..
			} => branch(then_block) && else_block.as_ref().is_none_or(branch),
			ExpressionKind::Catch { body, handler, .. } => branch(body) && branch(handler),
			ExpressionKind::Fallback { left, right } => fresh(left) && fresh(right),
			ExpressionKind::ObjectAlternative(_, value) => fresh(value),
			ExpressionKind::Do(block) | ExpressionKind::Sequence(block) => branch(block),
			ExpressionKind::Loop { body } => !body.any_break(&mut |value| !fresh(value)),
			ExpressionKind::Local(id) => body.local(*id).is_some_and(|s| {
				s.name.is_empty()
					&& s.item_of.is_none()
					&& !s.is_module_value
					&& !s.is_provider
					&& !s.is_reading
					&& s.capture_from.is_none()
					&& !body.modules.iter().any(|(slot, _)| slot == id)
			}),
			_ => false,
		}
	}

	pub(crate) fn check_borrowed_input(&mut self, body: &Body, value: &Value) {
		let expr = &value.expression;
		if self.selects_resource(body, expr) {
			self.error(
				codes::UNIQUE_COPY,
				"This expression would copy a resource for a borrow. Borrow its place directly or create a fresh value in each branch",
				expr.span,
			);
		} else if let Some((_, stored)) = value.stored
			&& self.types.ownership(stored) == Category::Unique
		{
			self.error(
				codes::UNIQUE_COPY,
				format!(
					"The value would be copied here into another type, but {} owns a resource. Use it with its own type",
					self.describe(stored)
				),
				expr.span,
			);
		} else if self.omits_resource(expr) {
			self.error(
				codes::UNIQUE_COPY,
				format!(
					"A branch gives a value that owns more than {}, and the rest would be destroyed before its use. Store the value in a variable first",
					self.describe(expr.value_type)
				),
				expr.span,
			);
		}
	}

	fn selects_resource(&self, body: &Body, expr: &Expression) -> bool {
		any_result(expr, &|result| {
			if let Some(root) = place_root(result) {
				// For example, the lowering of `pop` produces a temporary
				// containing a fresh value, not a borrow of the collection.
				body.local(root)
					.is_some_and(|s| !s.name.is_empty() || s.item_of.is_some())
					&& self.types.ownership(result.value_type) == Category::Unique
			} else {
				self.selects_resource(body, result)
			}
		})
	}

	/// A plain result copies the fields that it shows, but an owner moves out of its branch.
	fn omits_resource(&self, expr: &Expression) -> bool {
		let ty = expr.value_type;
		any_result(expr, &|result| {
			self.types.ownership(ty) == Category::Unique
				&& self.types.cleanup_projection(result.value_type, ty) == Cleanup::Partial
				|| self.omits_resource(result)
		})
	}
}

/// Tests the values that the branches of a conditional can give.
fn any_result(expr: &Expression, test: &dyn Fn(&Expression) -> bool) -> bool {
	let branch = |block: &Block| block.result.as_deref().is_some_and(test);
	match &expr.kind {
		ExpressionKind::If {
			then_block,
			else_block,
			..
		} => branch(then_block) || else_block.as_ref().is_some_and(branch),
		ExpressionKind::Catch { body, handler, .. } => branch(body) || branch(handler),
		ExpressionKind::Fallback { left, right } => test(left) || test(right),
		ExpressionKind::Do(block) | ExpressionKind::Sequence(block) => branch(block),
		ExpressionKind::Loop { body } => body.any_break(&mut |value| test(value)),
		_ => false,
	}
}
