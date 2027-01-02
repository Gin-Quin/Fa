//! What a store and a change of a collection tell their observers.

use fa_ir::{
	BinaryOperator, Block, Builtin, Call, Constant, Label, LengthUse, Operand, Overflow, Place,
	Range, SourceStep, Statement, Type, UnaryOperator, Value,
};

use super::Writer;
use crate::reactivity::parts::Part;

impl Writer<'_> {
	/// Stores the value, then tells it. One that is compared and equals the one before changes
	/// nothing.
	pub fn assign(&mut self, place: &Place, value: Value) {
		let part = self.code.part(place);
		let ty = place.value_type(self.code.function).expect("a valid place");
		let is_empty = place.path.is_empty()
			&& (self.known.as_ref()).is_some_and(|known| known.is_empty(place.local));
		self.statements.extend(self.finalize.take());
		if self.path(&part).is_none() || is_empty || !ty.is_compared() {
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
			Builtin::ArrayAppend => {
				let source = change.value.and_then(Operand::place);
				let count = self.length(source.expect("the collection to add"));
				let append = |writer: &mut Self| {
					if change.is_pool(code.function) {
						return writer.change(&length);
					}
					let start = writer.length(change.place);
					let ty = Type::Integer(Range::INT53);
					let end = writer.compute(ty, BinaryOperator::Add, start.clone(), count.clone());
					writer.change(&length);
					writer.change_items(&collection, start, end);
				};
				self.when_filled(count.clone(), append);
			}
			Builtin::ArrayReserve => {}
			Builtin::ArrayDelete | Builtin::ArrayTake if change.is_pool(code.function) => {
				self.change(&length);
				self.change(&collection.item(Some(change.indices[0].clone())));
			}
			Builtin::ArrayPop => {
				let count = self.length(change.place);
				let pop = |writer: &mut Self| {
					let ty = Type::Integer(Range::INT53);
					let last =
						writer.compute(ty, BinaryOperator::Subtract, count.clone(), integer(1));
					writer.change(&length);
					writer.change(&collection.item(Some(last)));
				};
				self.when_filled(count.clone(), pop);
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

	/// Tells changes that an empty collection does not make.
	fn when_filled(&mut self, count: Operand, write: impl FnOnce(&mut Self)) {
		let operator = BinaryOperator::Greater;
		let is_filled = self.compute(Type::Boolean, operator, count, integer(0));
		self.when(is_filled, write, |_| {});
	}

	/// Tells the items from a position to another one, and no item before them.
	fn change_items(&mut self, collection: &Part, start: Operand, end: Operand) {
		let index = self.temporary(Type::Integer(Range::INT53), Value::Use(start));
		let position = Operand::Place(index.into());
		let label = self.new_label();
		let before = std::mem::take(&mut self.statements);
		let is_end = self.compute(Type::Boolean, BinaryOperator::Equal, position.clone(), end);
		let leave = |writer: &mut Self| writer.statements.push(Statement::Break(label));
		self.when(is_end, leave, |_| {});
		self.change(&collection.item(Some(position.clone())));
		self.statements.push(Statement::Assign {
			place: index.into(),
			value: Value::Binary {
				operator: BinaryOperator::Add,
				left: position,
				right: integer(1),
				overflow: Overflow::Impossible,
			},
		});
		let statements = std::mem::replace(&mut self.statements, before);
		self.statements.push(Statement::Loop {
			label,
			parallel: None,
			body: Block { statements },
		});
	}

	/// A label that no loop of the function has.
	fn new_label(&mut self) -> Label {
		let statements = self.code.function.body.all_statements();
		let labels = statements.filter_map(|statement| match statement {
			Statement::Loop { label, .. } => Some(label.0 + 1),
			_ => None,
		});
		let label = Label(labels.max().unwrap_or(0) + self.added_loops);
		self.added_loops += 1;
		label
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
			if !ty.is_compared() {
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
