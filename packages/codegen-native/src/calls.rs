//! Calls: arguments, results and failures.

use fa_ir::{Builtin, Call, Callee, FunctionId, LocalId, Operand, Ownership, Type};

use crate::convention::{Convention, Return, Slots, passing};
use crate::function::Body;
use crate::layout::Layout;
use crate::llvm::{BOOLEAN, Machine, Word};
use crate::module::Writer;
use crate::printing::Context;
use crate::runtime;
use crate::tasks::is_copied;
use crate::type_functions::Transfer;
use crate::unsupported::Result;
use crate::variadic::Gathered;

/// What stays to do with a value when a call or a block ends, by a success or by a failure.
#[derive(Clone)]
pub enum Ending<'a> {
	/// The value that a local can still have.
	Local(LocalId),
	Release(&'a Type, Word),
	/// The slot holds a value of the first type that was lent as the second one.
	ReleaseLent(&'a Type, &'a Type, Word),
	/// The owner takes back what a callee could change.
	Return {
		lent: (&'a Type, Word),
		owner: (&'a Type, Word),
	},
	/// The items that separate places lent to one array.
	Gathered(Gathered<'a>),
	/// The destructor of a local that can own a value.
	Destroy(LocalId, FunctionId),
	/// Destroys what a destructor left for later, down to a number of values that waited before.
	DestroyChildren(Word),
	/// Runs the pending blocks and waits for the detached tasks.
	Drain,
	/// Lets the other threads have the contents of a shared value.
	LeaveContents(Word),
}

/// What a parameter asks of an argument.
struct Expected<'a> {
	ownership: Ownership,
	value_type: &'a Type,
	is_followed: bool,
}

/// The function that a call reaches.
struct Target<'a> {
	/// A function of the program, unless the call goes through a value.
	function: Option<FunctionId>,
	convention: Convention,
	/// What a function value captured.
	environment: Word,
	parameters: Vec<Expected<'a>>,
	result: &'a Type,
	errors: Option<&'a Type>,
}

impl<'a> Body<'_, 'a> {
	/// The type that the callee gives.
	pub fn result_type(&self, call: &Call) -> &'a Type {
		(call.callee).result(self.writer.module.program, self.function)
	}

	/// Calls a function. Its result goes to `slot`, which has the type of the result, or comes
	/// back in a register when no slot is given.
	pub fn call(&mut self, call: &Call, slot: Option<&Word>) -> Result<Option<Word>> {
		let target = match call.callee {
			Callee::Function(id) => {
				let callee = self.writer.module.program.function(id);
				let parameters = callee.parameters().iter();
				Target {
					function: Some(id),
					convention: self.writer.module.convention(id),
					environment: Word::null(),
					parameters: parameters
						.map(|local| Expected {
							ownership: passing(
								local.ownership,
								local.is_followed,
								&local.value_type,
							),
							value_type: &local.value_type,
							is_followed: local.is_followed,
						})
						.collect(),
					result: &callee.result,
					errors: callee.errors.as_ref(),
				}
			}
			Callee::Indirect(local) => {
				let signature = self.function.signature(local);
				let (address, _) = self.storage(local);
				let [code, environment] = self.writer.load_function(&address);
				let parameters = signature.parameters.iter();
				Target {
					function: None,
					convention: Convention::of_value(code.name, signature),
					environment,
					parameters: parameters
						.map(|parameter| Expected {
							ownership: passing(
								parameter.ownership,
								parameter.is_followed,
								&parameter.value_type,
							),
							value_type: &parameter.value_type,
							is_followed: parameter.is_followed,
						})
						.collect(),
					result: &signature.result,
					errors: signature.errors.as_ref(),
				}
			}
			Callee::Builtin(Builtin::ConsoleLog | Builtin::ConsoleError) => {
				self.write_line(call)?;
				return Ok(None);
			}
			Callee::Builtin(operation) if operation.observes() => {
				self.observer_call(operation, &call.arguments)?;
				return Ok(None);
			}
			Callee::Builtin(_) => {
				match call.array_change() {
					Some(change) => self.change_array(&change, None)?,
					None => self.task_call(call, None)?,
				}
				return Ok(None);
			}
		};
		self.call_function(target, call, slot)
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
		callee: Target<'a>,
		call: &Call,
		slot: Option<&Word>,
	) -> Result<Option<Word>> {
		let waits = callee.convention.waits && !call.blocks;
		let has_versions =
			(callee.function).is_some_and(|function| self.writer.module.has_versions(function));
		let mut endings = Vec::new();
		// The errors that this call receives, with their places.
		let mut failures = Vec::new();
		let arguments: Vec<_> = (call.arguments.iter().zip(&callee.parameters))
			.map(|(operand, parameter)| match operand {
				Operand::Forward(place) => {
					let (argument, failure) = self.forward(place, parameter.value_type)?;
					failures.push(failure);
					Ok(argument)
				}
				Operand::Constant(_) if parameter.is_followed => {
					self.lasting_constant(operand, parameter.value_type)
				}
				_ => {
					let expected = (parameter.ownership, parameter.value_type);
					self.argument(operand, expected, (waits, has_versions), &mut endings)
				}
			})
			.collect::<Result<_>>()?;
		let convention = match callee.function {
			Some(function) => self.writer.callee(function, &arguments)?,
			None => callee.convention,
		};

		// A register brings no result of a call that can fail.
		let own_slot = (slot.is_none() && convention.result == Return::Slot)
			.then(|| self.writer.temporary(callee.result));
		let result = slot.or(own_slot.as_ref()).cloned();
		let error = (callee.errors).map(|errors| (errors, self.error_place(errors)));
		failures.extend(error.clone());
		let slots = Slots {
			environment: callee.environment,
			result: result.unwrap_or_else(Word::null),
			error: error.map_or_else(Word::null, |(_, place)| place),
		};
		let instruction = convention.call(slots, arguments);
		if call.blocks {
			self.writer.call(&runtime::OPEN_BLOCKING_CALL, &[]);
		}

		let answer = match convention.result {
			_ if convention.fails => {
				let mut status = self.writer.result(Machine::Pointer, instruction);
				if call.blocks {
					self.writer.call(&runtime::CLOSE_BLOCKING_CALL, &[]);
				} else if waits {
					status = self.wait_for(&status, &endings)?;
				}
				let crosses = convention.is_crossed && self.convention.is_crossed;
				self.check(&status, &failures, crosses, &endings)?;
				None
			}
			Return::Register(machine) => Some(self.writer.result(machine, instruction)),
			Return::Nothing | Return::Slot => {
				self.writer.emit(instruction);
				None
			}
		};
		self.end_all(&endings)?;
		if *callee.result == Type::Never {
			self.writer.close("unreachable");
		}
		if let (Some(answer), Some(slot)) = (&answer, slot) {
			self.writer.store(answer, slot);
			return Ok(None);
		}
		let read = own_slot.zip(Layout::of(callee.result).scalar);
		Ok(answer.or_else(|| read.map(|(own, machine)| self.writer.load(machine, &own))))
	}

	/// What the callee receives. `endings` collects what the caller does after the call. While the
	/// callee waits, another task can change the place of an argument that it only reads.
	fn argument(
		&mut self,
		operand: &Operand,
		(ownership, value_type): (Ownership, &'a Type),
		(callee_waits, has_versions): (bool, bool),
		endings: &mut Vec<Ending<'a>>,
	) -> Result<Word> {
		let layout = Layout::of(value_type);
		let is_scalar = layout.scalar.is_some();
		let is_kept = callee_waits
			&& ownership == Ownership::Borrowed
			&& is_copied(value_type)
			&& (layout.managed || !is_scalar)
			&& !matches!(operand, Operand::Constant(_));
		let is_copy = layout.managed && matches!(operand, Operand::Copy(_));
		match (ownership, operand) {
			(Ownership::Borrowed, _) if is_scalar && !is_kept && !is_copy => {
				self.read(operand, value_type)
			}
			(Ownership::Owned, _) if is_scalar => self.take(operand, value_type),
			(Ownership::Mutable, Operand::Borrow(place))
			| (Ownership::Borrowed, Operand::Place(place) | Operand::Borrow(place))
				if !is_kept =>
			{
				let (address, stored) = self.designate(place)?;
				let expected = (ownership, value_type);
				(self.writer).lend_argument(address, stored, expected, has_versions, endings)
			}
			(_, Operand::Gather(parts)) => self.gather(parts, (ownership, value_type), endings),
			(ownership, _) => {
				let slot = self.writer.temporary(value_type);
				self.store_operand(operand, value_type, &slot)?;
				if ownership == Ownership::Borrowed {
					endings.push(Ending::Release(value_type, slot.clone()));
				}
				Ok(match layout.scalar {
					Some(machine) => self.writer.load(machine, &slot),
					None => slot,
				})
			}
		}
	}

	/// The place of a constant that an observer can read after the call.
	pub fn lasting_constant(&mut self, constant: &Operand, value_type: &Type) -> Result<Word> {
		let place = self.writer.module.static_place(value_type);
		self.store_operand(constant, value_type, &place)?;
		Ok(place)
	}

	pub fn end_all(&mut self, endings: &[Ending]) -> Result<()> {
		(endings.iter()).try_for_each(|ending| self.end(ending))
	}

	/// Does what the end of a call or of a block asks for a value.
	pub fn end(&mut self, ending: &Ending) -> Result<()> {
		match ending {
			Ending::Local(local) => self.release_local(*local),
			Ending::Destroy(local, destructor) => self.destroy_local(*local, *destructor),
			Ending::DestroyChildren(waiting) => {
				let waiting = std::slice::from_ref(waiting);
				self.writer.call(&runtime::CLOSE_DESTRUCTOR, waiting);
				Ok(())
			}
			Ending::Drain => {
				self.drain();
				Ok(())
			}
			Ending::LeaveContents(hold) => {
				let hold = std::slice::from_ref(hold);
				self.writer.call(&runtime::LEAVE_CONTENTS, hold);
				Ok(())
			}
			_ => self.writer.end_loan(ending),
		}
	}

	/// Where a callee writes its error: directly in its final place when the types agree.
	pub fn error_place(&mut self, errors: &Type) -> Word {
		let (expected, receiver) = self.receiver();
		if expected == errors {
			receiver
		} else {
			self.writer.temporary(errors)
		}
	}

	/// Goes on after a call that succeeded. `failures` are those that arrive here, and `crosses`
	/// tells whether one can go further.
	pub fn check(
		&mut self,
		status: &Word,
		failures: &[(&Type, Word)],
		crosses: bool,
		endings: &[Ending],
	) -> Result<()> {
		if failures.is_empty() && !crosses {
			return Ok(());
		}
		let [success, failure] = [(); 2].map(|()| self.writer.label());
		let succeeded = (self.writer).result(BOOLEAN, format_args!("icmp eq {status}, null"));
		self.writer.branch(&succeeded, &success, &failure);
		self.writer.place(&failure);
		self.end_all(endings)?;
		self.recognize(status, failures, crosses)?;
		self.writer.place(&success);
		Ok(())
	}

	/// Leaves for the handler of the failure whose error stands where the status says. An unknown
	/// one leaves the function with its status: a call above recognizes it.
	fn recognize(
		&mut self,
		status: &Word,
		failures: &[(&Type, Word)],
		crosses: bool,
	) -> Result<()> {
		let Some(((errors, place), others)) = failures.split_first() else {
			self.leave(0)?;
			self.give_status(status);
			return Ok(());
		};
		if others.is_empty() && !crosses {
			return self.receive(errors, place);
		}
		let is_this = format!("icmp eq {status}, {}", place.name);
		let is_this = self.writer.result(BOOLEAN, is_this);
		self.choose(&is_this, |body, is_this| match is_this {
			true => body.receive(errors, place),
			false => body.recognize(status, others, crosses),
		})
	}

	/// Leaves for the handler of an error, which stands at a place that a callee received.
	fn receive(&mut self, errors: &Type, place: &Word) -> Result<()> {
		let (expected, receiver) = self.receiver();
		if receiver != *place {
			(self.writer).transfer(Transfer::Move, errors, place, expected, &receiver)?;
			self.writer.release(errors, place)?;
		}
		self.fail()
	}
}

impl Writer<'_, '_> {
	/// What a parameter receives for the value at an address, which is null for a reference to
	/// nothing. A value of another type is lent in a slot. So is one that needs another version of a
	/// function that has none.
	pub fn lend_argument<'t>(
		&mut self,
		address: Word,
		stored: &'t Type,
		(ownership, value_type): (Ownership, &'t Type),
		has_versions: bool,
		endings: &mut Vec<Ending<'t>>,
	) -> Result<Word> {
		let place = self.alternative(&address, stored, value_type);
		if let Some(place) = place.filter(|place| has_versions || !place.is_row()) {
			return Ok(place);
		}
		let is_changed = ownership == Ownership::Mutable;
		if has_versions && is_changed && self.module.overview.present(value_type) == Some(stored) {
			return Ok(Word::new(Machine::Present(address.is_row()), address.name));
		}
		let slot = self.temporary(value_type);
		self.lend_value(stored, &address, value_type, &slot)?;
		endings.push(match ownership {
			Ownership::Mutable => Ending::Return {
				lent: (value_type, slot.clone()),
				owner: (stored, address),
			},
			_ => Ending::ReleaseLent(stored, value_type, slot.clone()),
		});
		Ok(slot)
	}

	pub fn end_loans(&mut self, endings: &[Ending]) -> Result<()> {
		(endings.iter()).try_for_each(|ending| self.end_loan(ending))
	}

	/// Ends what a call lent.
	pub fn end_loan(&mut self, ending: &Ending) -> Result<()> {
		match ending {
			Ending::Release(value_type, slot) => self.release(value_type, slot),
			Ending::ReleaseLent(from, to, slot) => self.release_lent(from, to, slot),
			Ending::Return { lent, owner } => {
				let ((from, slot), (to, address)) = (lent, owner);
				self.transfer(Transfer::Return, from, slot, to, address)?;
				self.release_lent(to, from, slot)
			}
			Ending::Gathered(gathered) => self.end_gathered(gathered),
			Ending::Local(_)
			| Ending::Destroy(..)
			| Ending::DestroyChildren(_)
			| Ending::Drain
			| Ending::LeaveContents(_) => unreachable!("only the end of a block"),
		}
	}
}
