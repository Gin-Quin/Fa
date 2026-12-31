//! Function values: `design/native-code.md`, section 4.
//!
//! A value holds the address of an entry and an environment. The entry is a function of the
//! module that adds what the environment holds to the arguments of the call.

use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

use fa_ir::{
	Cell, Field, Function, FunctionId, FunctionType, Kind, Local, Operand, Ownership, Parameter,
	Place, Type,
};

use crate::calls::Ending;
use crate::convention::{Convention, Return, Slots, passing};
use crate::coroutines;
use crate::function::Body;
use crate::layout::{Layout, field_offset};
use crate::llvm::{Code, Machine, Word};
use crate::module::Writer;
use crate::runtime::{self, WORD};
use crate::type_functions::{TypeFunction, name};
use crate::unsupported::Result;
use crate::values::moves_last;

/// The offset of the environment in a function value. Its code stands before it.
const ENVIRONMENT: u64 = 8;

/// The offsets in an environment, after its number of owners: the address of what releases the
/// captured values, then these values. `Environment` in the runtime.
const RELEASE: u64 = 8;
pub const CAPTURED: u64 = 16;

/// What stands after the contents of a cell: what says which thread has them, or `Worker` in the
/// runtime.
const HOLD_SIZE: u64 = 8;
const WORKER_SIZE: u64 = 16;

/// Where it stands from the start of these contents.
pub fn after_contents(contents: &Type) -> u64 {
	Layout::of(contents).size.next_multiple_of(8)
}

/// What the environment of a forwarded callback holds: the address of the callback and that of
/// the place which receives its error.
const CALLBACK: u64 = CAPTURED;
const ERROR: u64 = CAPTURED + 8;

/// What an environment holds for an argument of the function.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Capture {
	/// A value, which it owns.
	Value,
	/// The address of a place, where a value of this type stands, or a row of this type.
	Place(Type, Machine),
}

/// Its part in the name of an entry.
impl Display for Capture {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		match self {
			Self::Value => output.write_str("value"),
			Self::Place(stored, Machine::Row) => write!(output, "row of {}", name(stored)),
			Self::Place(stored, _) => write!(output, "place of {}", name(stored)),
		}
	}
}

/// Where the captured arguments stand in an environment.
struct Environment {
	/// The values, side by side as the fields of a record. The addresses follow them.
	values: Type,
	size: u64,
	/// The offset of each argument.
	offsets: Vec<u64>,
}

impl Environment {
	fn of(function: &Function, captures: &[Capture]) -> Self {
		let arguments = captures.iter().zip(function.parameters());
		let fields: Vec<_> = (arguments.clone())
			.filter(|(capture, _)| **capture == Capture::Value)
			.map(|(_, parameter)| Field::new(&parameter.name, parameter.value_type.clone()))
			.collect();
		let mut positions = 0..fields.len();
		let values = Type::Record(fields.clone().into());
		// A record without fields would take a byte.
		let end = if fields.is_empty() {
			0
		} else {
			Layout::of(&values).size
		};
		let mut size = end.next_multiple_of(8);
		let offsets = (captures.iter())
			.map(|capture| match capture {
				Capture::Value => {
					let position = positions.next().expect("a field for each value");
					CAPTURED + field_offset(&fields, position)
				}
				Capture::Place(..) => {
					size += 8;
					CAPTURED + size - 8
				}
			})
			.collect();
		Self {
			values,
			size,
			offsets,
		}
	}
}

impl<'a> Body<'_, 'a> {
	/// Writes a function value with the first arguments of the function. `is_lent` tells that the
	/// block only lends the value to calls. Gives whether something has to release the value.
	pub fn create_closure(
		&mut self,
		id: FunctionId,
		arguments: &[Operand],
		target: &Word,
		is_lent: bool,
	) -> Result<bool> {
		let mut places = Vec::with_capacity(arguments.len());
		for argument in arguments {
			places.push(match argument {
				Operand::Borrow(place) => Some(self.designate(place)?),
				_ => None,
			});
		}
		let captures: Vec<_> = (places.iter())
			.map(|place| match place {
				Some((address, stored)) => Capture::Place((*stored).clone(), address.machine),
				None => Capture::Value,
			})
			.collect();
		let (environment, is_owned) = self.capture(id, arguments, &places, &captures, is_lent)?;
		let entry = (self.writer).type_function(TypeFunction::Closure(id, captures))?;
		self.writer.store_function([&entry, &environment], target);
		Ok(is_owned)
	}

	/// A new environment, or null when it would hold nothing. Gives whether it counts its owners.
	fn capture(
		&mut self,
		id: FunctionId,
		arguments: &[Operand],
		places: &[Option<(Word, &Type)>],
		captures: &[Capture],
		is_lent: bool,
	) -> Result<(Word, bool)> {
		if arguments.is_empty() {
			return Ok((Word::null(), false));
		}
		let function = self.writer.module.program.function(id);
		let layout = Environment::of(function, captures);
		// A function value that borrows a place never reaches the values of the modules.
		let is_borrowing = places.iter().any(Option::is_some);
		let is_owned = !(is_lent && is_borrowing) || Layout::of(&layout.values).managed;
		let environment = match is_owned {
			true => (self.writer).create_environment(layout.size, &layout.values)?,
			false => self.writer.frame_environment(layout.size),
		};
		for (index, argument) in moves_last(arguments) {
			let target = (self.writer).offset(&environment, layout.offsets[index]);
			if let Some((address, _)) = &places[index] {
				self.writer.store(address, &target);
			} else {
				let value_type = &function.parameters()[index].value_type;
				self.store_operand(argument, value_type, &target)?;
			}
		}
		Ok((environment, is_owned))
	}

	/// Lends a callback to a parameter whose type does not declare its errors. Gives the argument,
	/// then the errors of the callback and the place that receives them.
	pub fn forward(
		&mut self,
		callback: &Place,
		parameter: &Type,
	) -> Result<(Word, (&'a Type, Word))> {
		let (callback, stored) = self.locate(callback)?;
		let Type::Function(signature) = stored else {
			unreachable!("validated forward")
		};
		let errors = signature.errors.as_ref().expect("validated forward");
		let error = self.error_place(errors);

		let environment = self.writer.frame_environment(ERROR + 8 - CAPTURED);
		for (offset, part) in [(CALLBACK, &callback), (ERROR, &error)] {
			let place = self.writer.offset(&environment, offset);
			self.writer.store(part, &place);
		}
		let entry = TypeFunction::Forward(signature.as_ref().clone());
		let entry = self.writer.type_function(entry)?;
		let slot = self.writer.temporary(parameter);
		let function = self.writer.select(parameter, Kind::Function, &slot);
		(self.writer).store_function([&entry, &environment], &function);
		Ok((slot, (errors, error)))
	}
}

impl Writer<'_, '_> {
	/// Writes the entry of the closures that hold the first arguments of a function. Gives its
	/// parameters.
	pub fn enter_closure(
		&mut self,
		symbol: &str,
		id: FunctionId,
		captures: &[Capture],
	) -> Result<String> {
		let function = self.module.program.function(id);
		let (captured, others) = function.parameters().split_at(captures.len());
		let signature = FunctionType {
			parameters: others.iter().map(Parameter::from).collect(),
			result: function.result.clone(),
			errors: function.errors.clone(),
			is_async: function.is_async,
		};
		let entry = Convention::of_value(symbol, &signature);
		let waits = function.is_async;
		// Without anything to do after the call, the answer of the function is that of the entry.
		let waits = waits
			&& (captured.iter().zip(captures)).any(|(parameter, capture)| {
				matches!(capture, Capture::Place(stored, _) if *stored != parameter.value_type)
			});
		if waits {
			self.open_coroutine(&coroutines::waits());
		}
		let offsets = Environment::of(function, captures).offsets;
		let (mut arguments, mut endings) = (Vec::new(), Vec::new());
		for ((parameter, capture), offset) in captured.iter().zip(captures).zip(offsets) {
			let place = self.offset(&Convention::environment(), offset);
			arguments.push(self.captured_argument(parameter, capture, place, &mut endings)?);
		}
		arguments.extend(entry.own_arguments());

		let callee = self.callee(id, &arguments)?;
		let status = self.call_for_status(&callee, Convention::own_slots(), arguments);
		if waits {
			let cancelled = self.label();
			let status = self.wait_for(&status, &cancelled);
			self.end_loans(&endings)?;
			self.return_status(&status);
			self.place(&cancelled);
			self.end_loans(&endings)?;
			self.free_frame();
			self.close_coroutine();
		} else {
			self.end_loans(&endings)?;
			self.close(format_args!("ret {status}"));
		}
		Ok(entry.parameters())
	}

	/// Calls a function whose result goes to a slot in any case. Gives the status of the call.
	pub fn call_for_status(
		&mut self,
		callee: &Convention,
		slots: Slots,
		arguments: Vec<Word>,
	) -> Word {
		let target = slots.result.clone();
		let call = callee.call(slots, arguments);
		match callee.result {
			_ if callee.fails => return self.result(Machine::Pointer, call),
			Return::Register(machine) => {
				let result = self.result(machine, call);
				self.store(&result, &target);
			}
			Return::Nothing | Return::Slot => self.emit(call),
		}
		Word::null()
	}

	/// What the function receives for an argument that stands at a place of the environment.
	fn captured_argument<'t>(
		&mut self,
		parameter: &'t Local,
		capture: &'t Capture,
		mut place: Word,
		endings: &mut Vec<Ending<'t>>,
	) -> Result<Word> {
		let value_type = &parameter.value_type;
		let ownership = passing(parameter.ownership, parameter.is_followed, value_type);
		if let Capture::Place(stored, machine) = capture {
			let address = self.load(*machine, &place);
			place = self.lend_argument(address, stored, (ownership, value_type), true, endings)?;
		}
		Ok(match Layout::of(value_type).scalar {
			Some(machine) if ownership != Ownership::Mutable => self.load(machine, &place),
			_ => place,
		})
	}

	/// Writes the entry of a forwarded callback, which calls the callback with the place that the
	/// environment gives for its error. Gives its parameters.
	pub fn enter_forward(&mut self, symbol: &str, signature: &FunctionType) -> String {
		let entry = Convention::of_value(symbol, signature);
		let [callback, error] = [CALLBACK, ERROR].map(|offset| {
			let place = self.offset(&Convention::environment(), offset);
			self.load(Machine::Pointer, &place)
		});
		let [code, environment] = self.load_function(&callback);
		let slots = Slots {
			environment,
			error,
			..Convention::own_slots()
		};
		let callback = Convention::of_value(code.name, signature);
		let call = callback.call(slots, entry.own_arguments());
		let status = self.result(Machine::Pointer, call);
		self.close(format_args!("ret {status}"));
		entry.parameters()
	}

	/// An environment for values of this type, which are not written yet.
	pub fn create_environment(&mut self, size: u64, values: &Type) -> Result<Word> {
		let release = self.release_of(Some(values))?;
		let size = Word::new(WORD, size);
		Ok(self.compute(&runtime::ENVIRONMENT_CREATE, &[size, release]))
	}

	/// An environment that stays in the frame. The copies of the function value count no owner, and
	/// nothing releases what it holds.
	fn frame_environment(&mut self, size: u64) -> Word {
		let environment = Code::temporary(self, &format!("{{ i64, ptr, [{size} x i8] }}"), 16);
		self.store(&Word::new(WORD, -1), &environment);
		let release = self.offset(&environment, RELEASE);
		self.store(&Word::null(), &release);
		environment
	}

	/// Gives a new cell to a place: an environment that holds one value. Gives the place of this
	/// value, which is not written yet. Those of a worker then need [`Writer::open_worker`].
	pub fn create_cell(&mut self, cell: &Arc<Cell>, target: &Word) -> Result<Word> {
		let contents = &cell.contents.value_type;
		let is_held = self.module.overview.has_threads && cell.worker.is_none();
		let size = match cell.worker {
			Some(_) => after_contents(contents) + WORKER_SIZE,
			None if is_held => after_contents(contents) + HOLD_SIZE,
			None => Layout::of(contents).size,
		};
		let release = match cell.shown().next() {
			Some(_) => self.type_function(TypeFunction::Close(cell.clone()))?,
			None => self.release_of(Some(contents))?,
		};
		let size = Word::new(WORD, size);
		let cell = self.compute(&runtime::ENVIRONMENT_CREATE, &[size, release]);
		self.store(&cell, target);
		if is_held {
			let hold = self.after_contents(&cell, contents);
			self.store(&Word::new(WORD, 0), &hold);
		}
		Ok(self.offset(&cell, CAPTURED))
	}

	/// The place after the contents of a cell.
	pub fn after_contents(&mut self, cell: &Word, contents: &Type) -> Word {
		self.offset(cell, CAPTURED + after_contents(contents))
	}

	/// The code and the environment of the function value at an address.
	pub fn load_function(&mut self, address: &Word) -> [Word; 2] {
		[0, ENVIRONMENT].map(|offset| {
			let place = self.offset(address, offset);
			self.load(Machine::Pointer, &place)
		})
	}

	fn store_function(&mut self, [code, environment]: [&Word; 2], target: &Word) {
		self.store(code, target);
		let place = self.offset(target, ENVIRONMENT);
		self.store(environment, &place);
	}

	/// Another function value with the same environment.
	pub fn copy_function(&mut self, source: &Word, target: &Word) {
		let [code, environment] = self.load_function(source);
		let environment = self.compute(&runtime::ENVIRONMENT_COPY, &[environment]);
		self.store_function([&code, &environment], target);
	}

	pub fn release_function(&mut self, address: &Word) {
		let [_, environment] = self.load_function(address);
		self.call(&runtime::ENVIRONMENT_RELEASE, &[environment]);
	}
}
