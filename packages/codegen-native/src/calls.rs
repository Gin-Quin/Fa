//! Calls: arguments, results and failures.

use fa_ir::{Builtin, Call, Callee, FunctionId, Local, Operand, Ownership, Type};

use crate::convention::{Convention, Return};
use crate::function::Body;
use crate::layout::Layout;
use crate::llvm::{BOOLEAN, Machine, Word, list};
use crate::printing::Context;
use crate::runtime;
use crate::type_functions::Transfer;
use crate::unsupported::{Result, unsupported};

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
		let mut borrowed = Vec::new();
		let arguments: Vec<_> = (operands.iter().zip(callee.parameters()))
			.map(|(operand, parameter)| self.argument(operand, parameter, &mut borrowed))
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
				self.check(&status, errors, &place, &borrowed)?;
				None
			}
			(Return::Register(machine), None) => Some(self.writer.result(machine, instruction)),
			(_, None) => {
				self.writer.emit(instruction);
				None
			}
		};
		self.release_all(&borrowed)?;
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

	/// What the callee receives. The caller releases the values of `borrowed` after the call.
	fn argument(
		&mut self,
		operand: &Operand,
		parameter: &'a Local,
		borrowed: &mut Vec<(&'a Type, Word)>,
	) -> Result<Word> {
		let value_type = &parameter.value_type;
		let scalar = Layout::of(value_type).scalar.is_some();
		match parameter.ownership {
			Ownership::Borrowed if scalar => self.read(operand, value_type),
			Ownership::Owned if scalar => self.take(operand, value_type),
			Ownership::Mutable | Ownership::View => unsupported("a mutable parameter"),
			ownership => {
				if let (Ownership::Borrowed, Operand::Place(place)) = (ownership, operand) {
					let (address, from) = self.locate(place)?;
					if from == value_type {
						return Ok(address);
					}
				}
				let slot = self.writer.temporary(value_type);
				self.store_operand(operand, value_type, &slot)?;
				if ownership == Ownership::Borrowed {
					borrowed.push((value_type, slot.clone()));
				}
				Ok(slot)
			}
		}
	}

	fn release_all(&mut self, values: &[(&Type, Word)]) -> Result<()> {
		(values.iter()).try_for_each(|(value_type, slot)| self.writer.release(value_type, slot))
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
		borrowed: &[(&Type, Word)],
	) -> Result<()> {
		let [success, failure] = [(); 2].map(|()| self.writer.label());
		let succeeded = (self.writer).result(BOOLEAN, format_args!("icmp eq {status}, null"));
		self.writer.branch(&succeeded, &success, &failure);
		self.writer.place(&failure);
		self.release_all(borrowed)?;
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
