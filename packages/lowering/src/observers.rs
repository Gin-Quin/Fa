//! Observers: the code of a `watch` block and that of a `derived` value run again. This code keeps
//! the places that it follows, so nothing here says what makes it run: a later pass does.

use fa_checker::checked::{self, Expression, Type};
use fa_ir::{Builtin, Call, Callee, Constant, FieldOrigin, Operand, Place, Statement, Value};

use super::{Builder, Destination};

/// The fields of the object that keeps a derived value.
const VALUE: usize = 0;
const OBSERVER: usize = 1;

impl Builder<'_> {
	/// The place that a name stands for. That of a derived value is up to date.
	pub(super) fn binding(&mut self, local: checked::LocalId) -> Place {
		let mut place = self.bindings[&local].clone();
		if self.source[local.0 as usize].is_derived {
			self.refresh(&place);
			place.push_field(VALUE);
		}
		place
	}

	/// Names a place that an expression selects. The name can be that of the expression itself:
	/// a derived value keeps its own place, which holds its observer too.
	pub(super) fn name_place(&mut self, local: checked::LocalId, place: Place) {
		if !self.source[local.0 as usize].is_derived {
			self.bindings.insert(local, place);
		}
	}

	fn refresh(&mut self, derived: &Place) {
		let mut observer = derived.clone();
		observer.push_field(OBSERVER);
		let arguments = vec![Operand::Place(observer)];
		let refresh = Call::new(Callee::Builtin(Builtin::ObserverRefresh), arguments);
		let refresh = Statement::Call(refresh);
		// Nothing has changed since the statement before.
		if self.block.statements.last() != Some(&refresh) {
			self.emit(refresh);
		}
	}

	/// The observer is in its place before the block runs.
	pub(super) fn watch(&mut self, block: &Expression, destination: Destination) -> Operand {
		let ty = Type::Subscription;
		let (own, destination) = match destination {
			Destination::Declare(local, _) if self.source[local.0 as usize].value_type == ty => {
				(destination, Destination::Operand)
			}
			Destination::Operand | Destination::Temporary => {
				(Destination::Temporary, Destination::Operand)
			}
			_ => (Destination::Temporary, destination),
		};
		let observer = self.write(own, ty, Value::Observer);
		self.observe(Builtin::ObserverWatch, observer.clone(), block, None);
		self.write(destination, ty, Value::Use(observer))
	}

	/// The value is `none` until something reads it.
	pub(super) fn derive(&mut self, local: checked::LocalId, compute: &Expression) {
		let observer = self.write(Destination::Temporary, Type::Subscription, Value::Observer);
		let fields = [Operand::Constant(Constant::None), observer];
		let fields = fields.map(|field| (field, FieldOrigin::Written));
		let destination = self.named(local);
		let ty = self.source[local.0 as usize].value_type;
		self.write(destination, ty, Value::Record(fields.into_iter().collect()));
		let place = self.bindings[&local].clone();
		let mut observer = place.clone();
		observer.push_field(OBSERVER);
		let observer = Operand::Place(observer);
		self.observe(Builtin::ObserverDerive, observer, compute, Some(place));
	}

	/// Gives its code to an observer.
	fn observe(
		&mut self,
		operation: Builtin,
		observer: Operand,
		code: &Expression,
		kept: Option<Place>,
	) {
		let previous = self.notes.enter(self.context.types, code);
		let Operand::Place(code) = self.observer(code, kept) else {
			unreachable!("a closure has a place")
		};
		let arguments = vec![observer, Operand::Move(code)];
		self.emit(Statement::Call(Call::new(
			Callee::Builtin(operation),
			arguments,
		)));
		self.notes.leave(previous);
	}
}
