//! Function values: `design/native-code.md`, section 4.
//!
//! A value holds the address of an entry and an environment. The entry is a function of the
//! module that adds what the environment holds to the arguments of the call.

use fa_ir::{Field, Function, FunctionId, FunctionType, Operand, Parameter, Type};

use crate::convention::{Convention, Return};
use crate::function::Body;
use crate::layout::{Layout, field_offset};
use crate::llvm::{Machine, Word};
use crate::module::{Module, Writer};
use crate::runtime::{self, WORD};
use crate::type_functions::TypeFunction;
use crate::unsupported::Result;

/// The offset of the environment in a function value. Its code stands before it.
const ENVIRONMENT: u64 = 8;
/// The offset of the captured values in an environment, after its number of owners and the
/// address of what releases them: `Environment` in the runtime.
const CAPTURED: u64 = 16;

/// The captured values stand in the environment as the fields of a record.
fn captured_fields(function: &Function, count: usize) -> Vec<Field> {
	(function.parameters()[..count].iter())
		.map(|local| Field {
			name: local.name.clone(),
			value_type: local.value_type.clone(),
		})
		.collect()
}

impl Body<'_, '_> {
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
		self.writer.store(&entry, target);
		let place = self.writer.offset(target, ENVIRONMENT);
		self.writer.store(&environment, &place);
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
}

impl Module<'_> {
	/// Writes the entry of the closures that hold the first arguments of a function.
	pub fn write_closure(&mut self, id: FunctionId, captured: usize, symbol: String) -> Result<()> {
		let function = self.program.function(id);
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
		let mut writer = self.writer();
		let start = writer.offset(&Convention::environment(), CAPTURED);
		let fields = captured_fields(function, captured);
		let mut arguments = Vec::new();
		for (index, field) in fields.iter().enumerate() {
			let place = writer.offset(&start, field_offset(&fields, index));
			arguments.push(match Layout::of(&field.value_type).scalar {
				Some(machine) => writer.load(machine, &place),
				None => place,
			});
		}
		arguments.extend(entry.own_arguments());

		let callee = Convention::of(function);
		let call = callee.call(Convention::own_slots(), arguments);
		match callee.result {
			_ if callee.fails => {
				let status = writer.result(Machine::Pointer, call);
				writer.close(format_args!("ret {status}"));
			}
			Return::Register(machine) => {
				let result = writer.result(machine, call);
				writer.store(&result, &Convention::result_slot());
			}
			Return::Nothing | Return::Slot => writer.emit(call),
		}
		writer.close("ret ptr null");
		writer.finish(entry);
		Ok(())
	}
}

impl Writer<'_, '_> {
	/// The code and the environment of the function value at an address.
	pub fn load_function(&mut self, address: &Word) -> [Word; 2] {
		[0, ENVIRONMENT].map(|offset| {
			let place = self.offset(address, offset);
			self.load(Machine::Pointer, &place)
		})
	}

	/// Another function value with the same environment.
	pub fn copy_function(&mut self, source: &Word, target: &Word) {
		let [code, environment] = self.load_function(source);
		let environment = self.compute(&runtime::ENVIRONMENT_COPY, &[environment]);
		self.store(&code, target);
		let place = self.offset(target, ENVIRONMENT);
		self.store(&environment, &place);
	}

	pub fn release_function(&mut self, address: &Word) {
		let [_, environment] = self.load_function(address);
		self.call(&runtime::ENVIRONMENT_RELEASE, &[environment]);
	}
}
