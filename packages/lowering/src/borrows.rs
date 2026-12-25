//! Reading through `?.` keeps the owner alive until the end of the
//! statement. A store of the same expression can take the field on the
//! present branch, in which case ownership analysis releases its siblings.

use fa_checker::checked::{self, Category, Expression, ExpressionKind};
use fa_ir::{Operand, Place};

use super::{Builder, Destination, Projection, order};

impl Builder<'_> {
	/// Named and defaulted calls save their inputs in source order. The
	/// temporary for a read-only optional projection is still a loan.
	pub(super) fn optional_input(
		&mut self,
		block: &checked::Block,
		local: checked::LocalId,
		value: &Expression,
	) -> Option<Place> {
		let ExpressionKind::OptionalField { receiver, .. } = &value.kind else {
			return None;
		};
		let call = block.result.as_deref().or_else(|| {
			if let checked::Statement::Expression(expr) = block.statements.last()? {
				Some(expr)
			} else {
				None
			}
		})?;
		let ExpressionKind::Call {
			callee: checked::Callee::Function(id),
			arguments,
		} = &call.kind
		else {
			return None;
		};
		let position = arguments
			.iter()
			.position(|arg| matches!(arg.kind, ExpressionKind::Local(id) if id == local))?;
		if self.context.functions[id.0 as usize].body.locals[position].writes_through
			|| order::depends_on(receiver, &|id| {
				self.block_writes(block, &self.same_root(id))
			}) {
			return None;
		}
		self.optional_argument(value, &[])?.place().cloned()
	}

	pub(super) fn optional_argument(
		&mut self,
		value: &Expression,
		later: &[Expression],
	) -> Option<Operand> {
		let ExpressionKind::OptionalField { receiver, .. } = &value.kind else {
			return None;
		};
		if self.context.types.ownership(value.value_type) == Category::Ordinary
			|| order::depends_on(receiver, &|id| {
				later
					.iter()
					.any(|arg| self.writes(arg, &self.same_root(id)))
			}) {
			return None;
		}
		let mut owner = self
			.optional_argument(receiver, later)
			.unwrap_or_else(|| self.operand(receiver));
		let mut step = value;
		while let ExpressionKind::OptionalField {
			local,
			absent,
			field,
			..
		} = &step.kind
		{
			self.bindings
				.insert(*local, owner.place().expect("optional owner").clone());
			let test = self.operand(absent);
			let guard = Some(self.invert(test));
			// In `x?.y?.z` the first guarded borrow selects the optional
			// receiver `y`. The next presence test reads that borrow.
			let (selected, ty) = match &field.kind {
				ExpressionKind::OptionalField { receiver, .. } => (receiver, receiver.value_type),
				_ => (field, step.value_type),
			};
			let place = self.project(selected, Projection::Place);
			let local = self.borrow_at(Destination::Temporary, ty, place, guard);
			owner = Operand::Place(local.into());
			step = field;
		}
		Some(owner)
	}
}
