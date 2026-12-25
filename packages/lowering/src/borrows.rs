//! Reading through `?.` borrows each receiver until the end of the
//! statement. A store of the same expression can take the field on the
//! present branch, in which case ownership analysis releases its siblings.

use fa_checker::checked::{Expression, ExpressionKind};
use fa_ir::Place;

use super::{Builder, Destination, Projection};

impl Builder<'_> {
	pub(super) fn optional_place(&mut self, value: &Expression) -> Option<Place> {
		let ExpressionKind::OptionalField { receiver, .. } = &value.kind else {
			return None;
		};
		let mut owner = self.optional_place(receiver).unwrap_or_else(|| {
			let receiver = self.operand(receiver);
			receiver.place().expect("optional owner").clone()
		});
		let mut step = value;
		while let ExpressionKind::OptionalField {
			local,
			absent,
			field,
			..
		} = &step.kind
		{
			self.bindings.insert(*local, owner);
			let test = self.operand(absent);
			let guard = Some(self.invert(test));
			// In `x?.y?.z` the first guarded borrow selects the optional
			// receiver `y`. The next presence test reads that borrow.
			let (selected, ty) = match &field.kind {
				ExpressionKind::OptionalField { receiver, .. } => (receiver, receiver.value_type),
				_ => (field, step.value_type),
			};
			let place = self.project(selected, Projection::Place);
			owner = self
				.borrow_at(Destination::Temporary, ty, place, guard)
				.into();
			step = field;
		}
		Some(owner)
	}
}
