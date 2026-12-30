//! What a store and a change of a collection tell their observers.

use fa_ir::{
	BinaryOperator, Builtin, Call, Constant, LengthUse, Operand, Overflow, Place, Range,
	SourceStep, Statement, Type, UnaryOperator, Value,
};

use super::Writer;

/// Whether an equal value changes nothing: a scalar, or a member of a named union whose data is
/// one. Two cells have no equality. To compare two collections or two objects would cost more than to read them. `is_flat` of
/// the checker has the same rule for the derived values.
fn is_compared(ty: &Type) -> bool {
	ty.alternatives().iter().all(|ty| match ty {
		Type::Tagged(member) => member.data().is_none_or(is_compared),
		ty => ty.is_scalar() && !matches!(ty, Type::Cell(_)),
	})
}

impl Writer<'_> {
	/// Stores the value, then tells it. One that is compared and equals the one before changes
	/// nothing.
	pub fn assign(&mut self, place: &Place, value: Value) {
		let part = self.code.part(place);
		let ty = place.value_type(self.code.function).expect("a valid place");
		let is_empty = place.path.is_empty()
			&& (self.known.as_ref()).is_some_and(|known| known.is_empty(place.local));
		self.statements.extend(self.finalize.take());
		if self.path(&part).is_none() || is_empty || !is_compared(ty) {
			let place = place.clone();
			self.statements.push(Statement::Assign { place, value });
			return self.change(&part);
		}
		let value = match value {
			Value::Use(operand) if self.compares(ty, &operand) => operand,
			value => {
				let new = self.temporary(ty.clone(), value).into();
				match ty.is_immediate() {
					true => Operand::Place(new),
					false => Operand::Move(new),
				}
			}
		};
		let is_different = self.differ(place.clone(), value.clone());
		let place = place.clone();
		let store = |writer: &mut Self| {
			let value = Value::Use(value);
			writer.statements.push(Statement::Assign { place, value });
			writer.change(&part);
		};
		self.when(is_different, store, |_| {});
	}

	/// Whether an equality accepts the operand beside a place of this type.
	fn compares(&self, ty: &Type, operand: &Operand) -> bool {
		match operand {
			Operand::Constant(constant) => ty.accepts_for_equality(&constant.value_type()),
			operand => (operand.place())
				.and_then(|place| place.value_type(self.code.function))
				.is_some_and(|other| other == ty),
		}
	}

	fn differ(&mut self, place: Place, value: Operand) -> Operand {
		let value = match value {
			Operand::Constant(constant) => Operand::Constant(constant),
			value => Operand::Place(value.place().expect("a scalar").clone()),
		};
		self.compute(
			Type::Boolean,
			BinaryOperator::NotEqual,
			Operand::Place(place),
			value,
		)
	}

	fn length(&mut self, place: &Place) -> Operand {
		let length = Value::Unary {
			operator: UnaryOperator::Length(LengthUse::Value),
			operand: Operand::Place(place.clone()),
			overflow: Overflow::Impossible,
		};
		let length = self.temporary(Type::Integer(Range::INT53), length);
		Operand::Place(length.into())
	}

	/// Tells what a built-in is about to change in a collection.
	pub fn collection(&mut self, call: &Call) {
		let Some(change) = call.array_change() else {
			return;
		};
		let code = self.code;
		let collection = code.part(change.place);
		let length = collection.with([SourceStep::Length]);
		let items = collection.with([SourceStep::Items]);
		if self.path(&items).is_none() {
			return;
		}
		match change.method {
			Builtin::ArraySort | Builtin::ArrayReverse => self.change(&items),
			Builtin::ArraySwap => {
				for index in change.indices {
					self.change(&collection.item(Some(index.clone())));
				}
			}
			Builtin::ArrayPush => {
				let next = self.length(change.place);
				self.change(&length);
				self.change(&collection.item(Some(next)));
			}
			// Nothing has read the place of the item yet.
			Builtin::PoolAdd => self.change(&length),
			Builtin::ArrayDelete | Builtin::ArrayTake if change.is_pool(code.function) => {
				self.change(&length);
				self.change(&collection.item(Some(change.indices[0].clone())));
			}
			Builtin::ArrayPop => {
				let count = self.length(change.place);
				let is_filled = self.compute(
					Type::Boolean,
					BinaryOperator::Greater,
					count.clone(),
					integer(0),
				);
				let pop = |writer: &mut Self| {
					let ty = Type::Integer(Range::INT53);
					let last = writer.compute(ty, BinaryOperator::Subtract, count, integer(1));
					writer.change(&length);
					writer.change(&collection.item(Some(last)));
				};
				self.when(is_filled, pop, |_| {});
			}
			Builtin::TablePut => self.put(change.place, change.value.expect("the entry to put")),
			Builtin::TableTake => {
				self.change(&length);
				self.change(&code.taken(change.place, &change.indices[0]));
			}
			_ => {
				self.change(&length);
				self.change(&items);
			}
		}
	}

	/// A new entry changes the length. One that replaces another changes its value only.
	fn put(&mut self, table: &Place, entry: &Operand) {
		let code = self.code;
		let item = code.entry(table, entry);
		let ty = Type::Integer(Range::INT53);
		let key = code.key(table, entry);
		let found = self.compute(
			ty,
			BinaryOperator::KeyIndex,
			Operand::Place(table.clone()),
			key,
		);
		let is_new = self.compute(
			Type::Boolean,
			BinaryOperator::Less,
			found.clone(),
			integer(0),
		);
		let add = |writer: &mut Self| {
			writer.change(&code.part(table).with([SourceStep::Length]));
			writer.change(&item);
		};
		let replace = |writer: &mut Self| {
			let Some((old, new)) = code.values(table, &found, entry) else {
				return;
			};
			let value = item.with([SourceStep::Field("1".into())]);
			let ty = new.value_type(code.function).expect("a valid entry");
			if !is_compared(ty) {
				return writer.change(&value);
			}
			let is_different = writer.differ(old, Operand::Place(new));
			writer.when(is_different, |writer| writer.change(&value), |_| {});
		};
		self.when(is_new, add, replace);
	}
}

fn integer(value: i128) -> Operand {
	Operand::Constant(Constant::Integer(value.into()))
}
