//! Calls: arguments, results and failures.

use fa_ir::{Builtin, Call, Callee, FunctionId, Local, LocalId, Operand, Ownership, Type};

use crate::convention::{Convention, Return};
use crate::function::Body;
use crate::layout::Layout;
use crate::llvm::{BOOLEAN, Machine, Word, list};
use crate::printing::Context;
use crate::runtime;
use crate::type_functions::Transfer;
use crate::unsupported::{Result, unsupported};

/// What stays to do with a value when a call or a block ends, by a success or by a failure.
#[derive(Clone)]
pub enum Ending<'a> {
	Release(&'a Type, Word),
	/// The slot holds a value of the first type that was lent as the second one.
	ReleaseLent(&'a Type, &'a Type, Word),
	/// The owner takes back what a callee could change.
	Return {
		lent: (&'a Type, Word),
		owner: (&'a Type, Word),
	},
	/// The destructor of a local that can own a value.
	Destroy(LocalId, FunctionId),
	/// Destroys what a destructor left for later, down to a number of values that waited before.
	DestroyChildren(Word),
}

impl<'a> Body<'_, 'a> {
	/// The type that the callee gives.
	pub fn result_type(&self, call: &Call) -> &'a Type {
		(call.callee).result(self.writer.module.program, self.function)
	}

	/// Calls a function. Its result goes to `slot`, which has the type of the result, or comes
	/// back in a register when no slot is given.
	pub fn call(&mut self, call: &Call, slot: Option<&Word>) -> Result<Option<Word>> {
		let id = match call.callee {
			Callee::Function(id) => id,
			Callee::Indirect(_) => return unsupported("a call through a function value"),
			Callee::Builtin(Builtin::ConsoleLog | Builtin::ConsoleError) => {
				self.write_line(call)?;
				return Ok(None);
			}
			Callee::Builtin(_) => {
				let change = call.array_change().expect("validated change");
				self.change_array(&change, None)?;
				return Ok(None);
			}
		};
		self.call_function(id, &call.arguments, slot)
	}

	fn write_line(&mut self, call: &Call) -> Result<()> {
		for (index, argument) in call.arguments.iter().enumerate() {
			if index > 0 {
				self.writer.print_literal(" ");
			}
			self.print(Context::Alone, argument)?;
		}
		let errors = call.callee == Callee::Builtin(Builtin::ConsoleError);
		(self.writer).call(&runtime::WRITE_LINE, &[Word::boolean(errors)]);
		Ok(())
	}

	fn call_function(
		&mut self,
		id: FunctionId,
		operands: &[Operand],
		slot: Option<&Word>,
	) -> Result<Option<Word>> {
		let callee = self.writer.module.program.function(id);
		let convention = Convention::of(callee);
		let mut endings = Vec::new();
		let arguments: Vec<_> = (operands.iter().zip(callee.parameters()))
			.map(|(operand, parameter)| self.argument(operand, parameter, &mut endings))
			.collect::<Result<_>>()?;

		// A register brings no result of a call that can fail.
		let own_slot = (slot.is_none() && convention.result == Return::Slot)
			.then(|| self.writer.temporary(&callee.result));
		let result = slot.or(own_slot.as_ref()).cloned();
		let error = (callee.errors.as_ref()).map(|errors| (errors, self.error_place(errors)));
		let slots = [
			(convention.fails || convention.result == Return::Slot)
				.then(|| result.unwrap_or_else(|| Word::pointer("null"))),
			error.as_ref().map(|(_, place)| place.clone()),
		];
		let arguments: Vec<_> = slots.into_iter().flatten().chain(arguments).collect();
		let instruction = format!(
			"call {} {}({})",
			convention.answer(),
			convention.symbol,
			list(&arguments)
		);

		let answer = match (convention.result, error) {
			(_, Some((errors, place))) => {
				let status = self.writer.result(Machine::Pointer, instruction);
				self.check(&status, errors, &place, &endings)?;
				None
			}
			(Return::Register(machine), None) => Some(self.writer.result(machine, instruction)),
			(_, None) => {
				self.writer.emit(instruction);
				None
			}
		};
		self.end_all(&endings)?;
		if callee.result == Type::Never {
			self.writer.close("unreachable");
		}
		if let (Some(answer), Some(slot)) = (&answer, slot) {
			self.writer.store(answer, slot);
			return Ok(None);
		}
		let read = own_slot.zip(Layout::of(&callee.result).scalar);
		Ok(answer.or_else(|| read.map(|(own, machine)| self.writer.load(machine, &own))))
	}

	/// What the callee receives. `endings` collects what the caller does after the call.
	fn argument(
		&mut self,
		operand: &Operand,
		parameter: &'a Local,
		endings: &mut Vec<Ending<'a>>,
	) -> Result<Word> {
		let value_type = &parameter.value_type;
		let scalar = Layout::of(value_type).scalar.is_some();
		match (parameter.ownership, operand) {
			(Ownership::Borrowed, _) if scalar => self.read(operand, value_type),
			(Ownership::Owned, _) if scalar => self.take(operand, value_type),
			(Ownership::Mutable, Operand::Borrow(place)) => {
				let (address, stored) = self.designate(place)?;
				if let Some(address) = self.writer.alternative(&address, stored, value_type) {
					return Ok(address);
				}
				let slot = self.lend_as(&address, stored, value_type)?;
				endings.push(Ending::Return {
					lent: (value_type, slot.clone()),
					owner: (stored, address),
				});
				Ok(slot)
			}
			(Ownership::Borrowed, Operand::Place(place) | Operand::Borrow(place)) => {
				let (address, stored) = self.locate(place)?;
				if let Some(address) = self.writer.alternative(&address, stored, value_type) {
					return Ok(address);
				}
				let slot = self.lend_as(&address, stored, value_type)?;
				endings.push(Ending::ReleaseLent(stored, value_type, slot.clone()));
				Ok(slot)
			}
			(ownership, _) => {
				let slot = self.writer.temporary(value_type);
				self.store_operand(operand, value_type, &slot)?;
				if ownership == Ownership::Borrowed {
					endings.push(Ending::Release(value_type, slot.clone()));
				}
				Ok(slot)
			}
		}
	}

	/// Lends a value in a slot of another type.
	fn lend_as(&mut self, address: &Word, stored: &Type, value_type: &Type) -> Result<Word> {
		let slot = self.writer.temporary(value_type);
		(self.writer).transfer(Transfer::Lend, stored, address, value_type, &slot)?;
		Ok(slot)
	}

	fn end_all(&mut self, endings: &[Ending]) -> Result<()> {
		(endings.iter()).try_for_each(|ending| self.end(ending))
	}

	/// Does what the end of a call or of a block asks for a value.
	pub fn end(&mut self, ending: &Ending) -> Result<()> {
		match ending {
			Ending::Release(value_type, slot) => self.writer.release(value_type, slot),
			Ending::ReleaseLent(from, to, slot) => self.writer.release_lent(from, to, slot),
			Ending::Return { lent, owner } => {
				let ((from, slot), (to, address)) = (lent, owner);
				(self.writer).transfer(Transfer::Return, from, slot, to, address)?;
				self.writer.release_lent(to, from, slot)
			}
			Ending::Destroy(local, destructor) => self.destroy_local(*local, *destructor),
			Ending::DestroyChildren(waiting) => {
				let waiting = std::slice::from_ref(waiting);
				self.writer.call(&runtime::CLOSE_DESTRUCTOR, waiting);
				Ok(())
			}
		}
	}

	/// Where a callee writes its error: directly in its final place when the types agree.
	fn error_place(&mut self, errors: &Type) -> Word {
		let (expected, receiver) = self.receiver();
		if expected == errors {
			receiver
		} else {
			self.writer.temporary(errors)
		}
	}

	/// Goes on after a call that succeeded. A failure leaves for its handler.
	fn check(
		&mut self,
		status: &Word,
		errors: &Type,
		place: &Word,
		endings: &[Ending],
	) -> Result<()> {
		let [success, failure] = [(); 2].map(|()| self.writer.label());
		let succeeded = (self.writer).result(BOOLEAN, format_args!("icmp eq {status}, null"));
		self.writer.branch(&succeeded, &success, &failure);
		self.writer.place(&failure);
		self.end_all(endings)?;
		let (expected, receiver) = self.receiver();
		if receiver != *place {
			(self.writer).transfer(Transfer::Move, errors, place, expected, &receiver)?;
			self.writer.release(errors, place)?;
		}
		self.fail()?;
		self.writer.place(&success);
		Ok(())
	}
}
