//! What each statement looks at and changes.

use fa_ir::{
	BinaryOperator, Builtin, Call, Callee, LengthUse, LocalId, Operand, Place, SourceStep,
	Statement, Type, UnaryOperator, Value,
};

use super::{Argument, Code, Part, Taking, compares};

pub enum Access {
	Read(Part),
	/// The statement looks at the part when this index counts from the end.
	ReadFromEnd(Part, Operand),
	/// The statement itself changes the part.
	Store(Part),
	/// Something else names the part from now on, or during a call.
	Lend(Part, Receiver),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receiver {
	/// An alias in the same function.
	Alias(LocalId),
	Parameter(Callee, usize),
}

struct Accesses<'c, 'a> {
	code: &'c Code<'a>,
	found: Vec<Access>,
}

impl Code<'_> {
	pub fn accesses(&self, statement: &Statement) -> Vec<Access> {
		let mut found = Accesses {
			code: self,
			found: Vec::new(),
		};
		found.statement(statement);
		found.found
	}
}

impl Accesses<'_, '_> {
	fn look(&mut self, part: Part) {
		if self.code.is_observed {
			self.found.push(Access::Read(part));
		}
	}

	fn store(&mut self, part: Part) {
		self.found.push(Access::Store(part));
	}

	/// The indices that lead to a place.
	fn way(&mut self, place: &Place) {
		place.indices().for_each(|index| self.read(index));
	}

	fn read(&mut self, operand: &Operand) {
		if self.code.is_observed
			&& let Some(place) = operand.place()
		{
			self.way(place);
			self.look(self.code.part(place));
		}
	}

	fn read_all(&mut self, operands: &[Operand]) {
		operands.iter().for_each(|operand| self.read(operand));
	}

	/// Looks at which kind of value the operand holds, not at what is in it.
	fn test(&mut self, operand: &Operand) {
		let Some(place) = operand.place() else { return };
		self.way(place);
		let part = self.code.part(place);
		let ty = place.value_type(self.code.function);
		self.look(match ty.is_some_and(Type::is_scalar) {
			true => part,
			false => part.with([SourceStep::Present]),
		});
	}

	fn statement(&mut self, statement: &Statement) {
		if let Some((local, part)) = self.code.alias(statement) {
			let returned = self.code.returned(statement);
			let returned = returned.map(|selection| (part.clone(), Receiver::Alias(selection)));
			self.found
				.extend(returned.map(|(part, receiver)| Access::Lend(part, receiver)));
			if self.code.names[local.index()].is_none() {
				let owner = self.code.selected(statement);
				let named = [Some(part), owner].into_iter().flatten();
				let lent = named.map(|part| Access::Lend(part, Receiver::Alias(local)));
				self.found.extend(lent);
			}
			let (place, guard) = match statement {
				Statement::Borrow { place, guard, .. }
				| Statement::Reborrow { place, guard, .. } => (place, guard),
				Statement::Declare {
					value: Some(Value::Select(Some(selected))),
					..
				}
				| Statement::Assign {
					value: Value::Select(Some(selected)),
					..
				} => (&selected.place, &selected.guard),
				_ => return,
			};
			self.way(place);
			return self.read_all(guard.as_slice());
		}
		match statement {
			Statement::Declare {
				local,
				value: Some(value),
			} => self.value(value, Some(*local)),
			Statement::Assign {
				value: Value::Select(_),
				..
			} => {}
			Statement::Assign { place, value } => {
				self.value(value, None);
				self.way(place);
				self.store(self.code.part(place));
			}
			Statement::Call(call) => self.call(call, None),
			Statement::Start(start) => {
				let callee = Callee::Function(start.function);
				self.arguments(callee, &start.arguments, Taking::Detached);
			}
			Statement::If { condition, .. } => self.read(condition),
			Statement::Return(Some(operand)) | Statement::Throw(operand) => self.read(operand),
			Statement::AssertionFailed(assertion) => self.read_all(&assertion.operands),
			_ => {}
		}
	}

	fn value(&mut self, value: &Value, target: Option<LocalId>) {
		match value {
			Value::Use(operand) => self.read(operand),
			Value::Is(operand, _) => self.test(operand),
			Value::Closure(function, captures) => {
				self.arguments(Callee::Function(*function), captures, Taking::Closure);
			}
			Value::Slice(operands) => self.read_all(&operands[..]),
			Value::Transform(_, operands) => self.read_all(operands),
			Value::Unary {
				operator: UnaryOperator::Length(purpose),
				operand,
				..
			} => self.length(*purpose, operand, target),
			Value::Unary { operand, .. } => self.read(operand),
			Value::Binary {
				operator,
				left,
				right,
				..
			} => self.binary(*operator, left, right),
			Value::Call(call) => self.call(call, target),
			Value::Start(start) => {
				let callee = Callee::Function(start.function);
				self.arguments(callee, &start.arguments, Taking::Start);
			}
			Value::Record(_) | Value::Array(_) | Value::Tag(..) => {
				self.read_all(value.inputs());
				if target.is_none_or(|local| !self.code.ignored.contains(&local)) {
					value.inputs().iter().for_each(|input| self.count(input));
				}
			}
			Value::Select(_)
			| Value::Arguments
			| Value::Module(_)
			| Value::Observer
			| Value::Source(_)
			| Value::SourceAmong(_) => {}
		}
	}

	fn length(&mut self, purpose: LengthUse, operand: &Operand, target: Option<LocalId>) {
		let Some(place) = operand.place() else { return };
		let is_text = place.value_type(self.code.function) == Some(&Type::String);
		if is_text || purpose == LengthUse::Walk {
			return self.read(operand);
		}
		self.way(place);
		// The test of an index reads the item instead, and what counts with the length reads it.
		let is_given = target.is_none_or(|local| self.code.given.contains(&local));
		if purpose == LengthUse::Value || is_given {
			self.look(self.code.part(place).with([SourceStep::Length]));
		}
	}

	/// Looks at the length that the operand holds for the test of an index.
	fn count(&mut self, operand: &Operand) {
		if let Some(place) = operand.place()
			&& let Some(collection) = self.code.bounds.get(&place.local)
		{
			self.look(self.code.part(collection).with([SourceStep::Length]));
		}
	}

	/// The test of an index looks at the item, and at the length for an index that counts from the
	/// end.
	fn compare(&mut self, bound: &Operand, index: &Operand) {
		let Some(bound) = bound.place().filter(|place| place.path.is_empty()) else {
			return;
		};
		if let Some(collection) = self.code.bounds.get(&bound.local) {
			let item = self.code.part(collection).item(Some(index.clone()));
			self.look(item.with([SourceStep::Present]));
		} else if let Some(&length) = self.code.lowest.get(&bound.local) {
			if let Operand::Constant(_) = index {
				self.count(&Operand::Place(length.into()));
			} else if self.code.is_observed {
				let part = self.code.part(self.code.bounds[&length]);
				let part = part.with([SourceStep::Length]);
				self.found.push(Access::ReadFromEnd(part, index.clone()));
			}
		}
	}

	fn binary(&mut self, operator: BinaryOperator, left: &Operand, right: &Operand) {
		if operator == BinaryOperator::KeyIndex {
			let table = left.place().expect("the place of a table");
			self.way(table);
			let item = self.code.keyed(table, right);
			self.look(item.with([SourceStep::Present]));
			return self.read(right);
		}
		if matches!(
			operator,
			BinaryOperator::IsLive | BinaryOperator::Departures
		) {
			let pool = left.place().expect("the place of a pool");
			self.way(pool);
			let item = self.code.part(pool).item(Some(right.clone()));
			self.look(item.with([SourceStep::Present]));
			return self.read(right);
		}
		if operator == BinaryOperator::SlotOf {
			let places = [left, right].map(|operand| operand.place().expect("a place"));
			return places.into_iter().for_each(|place| self.way(place));
		}
		let is_none = |operand: &Operand| match operand {
			Operand::Constant(constant) => constant.value_type() == Type::None,
			_ => false,
		};
		if is_none(left) || is_none(right) {
			self.test(left);
			return self.test(right);
		}
		if compares(operator) {
			self.compare(left, right);
			self.compare(right, left);
		} else {
			for operand in [left, right] {
				// The test of an index that counts from the end has looked at the length.
				let is_tested =
					|length: &LocalId| operand.place().is_some_and(|place| place.local == *length);
				if !self.code.lowest.values().any(is_tested) {
					self.count(operand);
				}
			}
		}
		self.read(left);
		self.read(right);
	}

	fn call(&mut self, call: &Call, target: Option<LocalId>) {
		match call.callee {
			Callee::Builtin(method) if method.observes() => {}
			Callee::Builtin(method) if method.changes_first_argument() => {
				self.collection(method, call, target);
			}
			Callee::Builtin(_) => self.read_all(&call.arguments),
			Callee::Function(function) if self.code.is_foreign(function) => {
				self.read_all(&call.arguments);
				self.code
					.changed_by_c(call)
					.for_each(|part| self.store(part));
			}
			callee => {
				if let Callee::Indirect(local) = callee {
					self.read(&Operand::Place(local.into()));
				}
				self.arguments(callee, &call.arguments, Taking::Call);
			}
		}
	}

	fn arguments(&mut self, callee: Callee, arguments: &[Operand], taking: Taking) {
		for (position, operand) in arguments.iter().enumerate() {
			let (_, seen) = self.code.parameter(callee, position);
			let receiver = Receiver::Parameter(callee, position);
			let parts = match self.code.argument(operand, taking, seen) {
				Argument::Value => {
					self.read(operand);
					continue;
				}
				Argument::Part(part) => {
					self.way(operand.place().expect("a lent place"));
					vec![part]
				}
				Argument::Gathered(parts) => parts,
			};
			let lent = parts.into_iter().map(|part| Access::Lend(part, receiver));
			self.found.extend(lent);
		}
	}

	/// A built-in that changes a collection. It reads what it gives back, when the code uses it, and
	/// the items that it puts in another order.
	fn collection(&mut self, method: Builtin, call: &Call, target: Option<LocalId>) {
		let change = call.array_change().expect("a validated change");
		let collection = self.code.part(change.place);
		self.way(change.place);
		self.read_all(&call.arguments[1..]);
		let is_used = target.is_some_and(|local| self.code.is_used(local));
		let items = collection.with([SourceStep::Items]);
		let length = collection.with([SourceStep::Length]);
		match method {
			Builtin::ArraySort | Builtin::ArrayReverse => {
				self.look(items.clone());
				self.store(items);
			}
			Builtin::ArraySwap => {
				for index in change.indices {
					let item = collection.item(Some(index.clone()));
					self.look(item.clone());
					self.store(item);
				}
			}
			Builtin::PoolAdd => self.store(length),
			Builtin::ArrayAppend if change.is_pool(self.code.function) => self.store(length),
			Builtin::ArrayReserve => {}
			Builtin::ArrayDelete | Builtin::ArrayTake if change.is_pool(self.code.function) => {
				let item = collection.item(Some(change.indices[0].clone()));
				if is_used {
					self.look(item.clone());
				}
				self.store(item);
				self.store(length);
			}
			Builtin::TablePut => {
				let entry = change.value.expect("the entry to put");
				let item = self.code.entry(change.place, entry);
				if is_used {
					self.look(item.with([SourceStep::Present]));
				}
				self.store(item);
				self.store(length);
			}
			Builtin::TableTake => {
				let item = self.code.taken(change.place, &change.indices[0]);
				if is_used {
					self.look(item.clone());
				}
				self.store(item);
				self.store(length);
			}
			_ => {
				if is_used {
					self.look(items.clone());
				}
				self.store(items);
				self.store(length);
			}
		}
	}
}
