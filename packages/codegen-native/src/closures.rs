//! Function values: `design/native-code.md`, section 4.
//!
//! A value holds the address of an entry and an environment. The entry is a function of the
//! module that adds what the environment holds to the arguments of the call.

use fa_ir::{Field, Function, FunctionId, FunctionType, Kind, Operand, Parameter, Place, Type};

use crate::convention::{Convention, Return, Slots};
use crate::function::Body;
use crate::layout::{Layout, field_offset};
use crate::llvm::{Code, Machine, Word};
use crate::module::Writer;
use crate::runtime::{self, WORD};
use crate::type_functions::TypeFunction;
use crate::unsupported::Result;

/// The offset of the environment in a function value. Its code stands before it.
const ENVIRONMENT: u64 = 8;

/// The offsets in an environment, after its number of owners: the address of what releases the
/// captured values, then these values. `Environment` in the runtime.
const RELEASE: u64 = 8;
const CAPTURED: u64 = 16;
/// What the environment of a forwarded callback holds: the address of the callback and that of
/// the place which receives its error.
const CALLBACK: u64 = CAPTURED;
const ERROR: u64 = CAPTURED + 8;

/// The captured values stand in the environment as the fields of a record.
fn captured_fields(function: &Function, count: usize) -> Vec<Field> {
	(function.parameters()[..count].iter())
		.map(|local| Field {
			name: local.name.clone(),
			value_type: local.value_type.clone(),
		})
		.collect()
}

impl<'a> Body<'_, 'a> {
	/// Writes a function value with the first arguments of the function.
	pub fn create_closure(
		&mut self,
		id: FunctionId,
		captures: &[Operand],
		target: &Word,
	) -> Result<()> {
		let entry = TypeFunction::Closure(id, captures.len());
		let entry = self.writer.type_function(entry)?;
		let environment = self.capture(id, captures)?;
		self.writer.store_function([&entry, &environment], target);
		Ok(())
	}

	/// A new environment, or null when it would hold nothing.
	fn capture(&mut self, id: FunctionId, captures: &[Operand]) -> Result<Word> {
		if captures.is_empty() {
			return Ok(Word::null());
		}
		let fields = captured_fields(self.writer.module.program.function(id), captures.len());
		let record = Type::Record(fields.clone());
		let layout = Layout::of(&record);
		let release = match layout.managed {
			true => (self.writer).type_function(TypeFunction::Release(record))?,
			false => Word::null(),
		};
		let size = Word::new(WORD, layout.size);
		let environment = (self.writer).compute(&runtime::ENVIRONMENT_CREATE, &[size, release]);
		let start = self.writer.offset(&environment, CAPTURED);
		self.store_fields(captures, &fields, &start)?;
		Ok(environment)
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

		// Everything stays in this frame during the call: the copies of the argument count no owner.
		let environment = Code::temporary(&mut self.writer, "{ i64, ptr, ptr, ptr }", 8);
		self.writer.store(&Word::new(WORD, -1), &environment);
		for (offset, part) in [
			(RELEASE, &Word::null()),
			(CALLBACK, &callback),
			(ERROR, &error),
		] {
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
		symbol: &TypeFunction,
		id: FunctionId,
		captured: usize,
	) -> String {
		let function = self.module.program.function(id);
		let signature = FunctionType {
			parameters: (function.parameters()[captured..].iter())
				.map(|local| Parameter {
					value_type: local.value_type.clone(),
					ownership: local.ownership,
				})
				.collect(),
			result: function.result.clone(),
			errors: function.errors.clone(),
		};
		let entry = Convention::of_value(symbol, &signature);
		let fields = captured_fields(function, captured);
		let mut arguments = Vec::new();
		for (index, field) in fields.iter().enumerate() {
			let offset = CAPTURED + field_offset(&fields, index);
			let place = self.offset(&Convention::environment(), offset);
			arguments.push(match Layout::of(&field.value_type).scalar {
				Some(machine) => self.load(machine, &place),
				None => place,
			});
		}
		arguments.extend(entry.own_arguments());

		let callee = self.module.convention(id);
		let call = callee.call(Convention::own_slots(), arguments);
		match callee.result {
			_ if callee.fails => {
				let status = self.result(Machine::Pointer, call);
				self.close(format_args!("ret {status}"));
			}
			Return::Register(machine) => {
				let result = self.result(machine, call);
				self.store(&result, &Convention::result_slot());
			}
			Return::Nothing | Return::Slot => self.emit(call),
		}
		self.close("ret ptr null");
		entry.parameters()
	}

	/// Writes the entry of a forwarded callback, which calls the callback with the place that the
	/// environment gives for its error. Gives its parameters.
	pub fn enter_forward(&mut self, symbol: &TypeFunction, signature: &FunctionType) -> String {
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
