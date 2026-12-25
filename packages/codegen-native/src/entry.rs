//! The function that the runtime calls. It runs the program or one of its tests and gives the
//! status.

use fa_ir::FunctionId;

use crate::convention::{Convention, Return};
use crate::llvm::{BOOLEAN, Machine, Word};
use crate::module::{Module, Writer};
use crate::printing::Context;
use crate::runtime;
use crate::unsupported::Result;

const STATUS: Machine = Machine::Integer(32);

pub fn write(module: &mut Module<'_>) -> Result<()> {
	let program = module.program;
	let mut writer = module.writer();
	if program.tests.is_empty() {
		writer.enter(program.entry)?;
	} else {
		writer.enter_test()?;
	}
	writer.finish("i32 @fa_entry()");
	Ok(())
}

impl Writer<'_, '_> {
	/// The first argument of a test program is the position of the test to run.
	fn enter_test(&mut self) -> Result<()> {
		let tests = &self.module.program.tests;
		let cases: Vec<_> = (0..tests.len())
			.map(|index| (index, self.label()))
			.collect();
		let none = self.label();
		let index = self.compute(&runtime::TEST_INDEX, &[]);
		self.switch(&index, &cases, &none);
		for ((_, label), test) in cases.iter().zip(tests) {
			self.place(label);
			self.enter(test.function)?;
		}
		self.place(&none);
		self.close("ret i32 0");
		Ok(())
	}

	/// Calls an entry and returns its status.
	fn enter(&mut self, entry: FunctionId) -> Result<()> {
		let entry = self.module.program.function(entry);
		let convention = Convention::of(entry);
		let symbol = &convention.symbol;
		let status = match (&entry.errors, convention.result) {
			(Some(errors), result) => {
				let error = self.temporary(errors);
				let slot = self.temporary(&entry.result);
				let call = format!("call ptr {symbol}({slot}, {error})");
				let failure = self.result(Machine::Pointer, call);
				let [success, failed] = [(); 2].map(|()| self.label());
				let succeeded = self.result(BOOLEAN, format_args!("icmp eq {failure}, null"));
				self.branch(&succeeded, &success, &failed);
				self.place(&failed);
				self.print_literal("error: ");
				self.print(Context::Alone, errors, &error)?;
				self.call(&runtime::WRITE_LINE, &[Word::boolean(true)]);
				self.close("ret i32 1");
				self.place(&success);
				(result == Return::Slot).then(|| self.load(Machine::Integer(64), &slot))
			}
			(None, Return::Register(machine)) => {
				Some(self.result(machine, format_args!("call {machine} {symbol}()")))
			}
			(None, _) => {
				self.emit(format_args!("call void {symbol}()"));
				None
			}
		};
		let status = match status {
			Some(status) => self.result(STATUS, format_args!("trunc {status} to {STATUS}")),
			None => Word::new(STATUS, 0),
		};
		self.close(format_args!("ret {status}"));
		Ok(())
	}
}
