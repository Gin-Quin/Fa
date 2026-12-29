//! The functions that the runtime gives to the standard library: `design/platform.md`. Each one
//! follows the usual convention, and calls the function `fa_` of the same name.

use fa_ir::{Function, Platform};

use crate::convention::{Convention, Return};
use crate::coroutines::{frame, waits};
use crate::llvm::{BOOLEAN, Machine, Word, list};
use crate::module::{HIDDEN, Module, Writer};
use crate::runtime::extension;

pub fn write(module: &mut Module<'_>, function: &Function, platform: &Platform) {
	let convention = Convention::of(function);
	let mut writer = module.writer();
	let arguments = convention.own_arguments();
	if function.is_async {
		writer.open_coroutine(&waits());
		let inputs: Vec<_> = arguments.chain([frame()]).collect();
		let waits = writer.call_runtime(&platform.name, Some(BOOLEAN), &inputs);
		writer.wait_if(&waits.expect("an answer"));
		writer.close_coroutine();
	} else {
		let place = (convention.result == Return::Slot).then(Convention::result_slot);
		let inputs: Vec<_> = place.into_iter().chain(arguments).collect();
		let machine = match convention.result {
			Return::Register(machine) => Some(machine),
			_ => None,
		};
		match writer.call_runtime(&platform.name, machine, &inputs) {
			Some(result) => writer.close(format_args!("ret {result}")),
			None => writer.close("ret void"),
		}
	}
	writer.finish(format_args!("{HIDDEN} {convention}"));
}

impl Writer<'_, '_> {
	fn call_runtime(
		&mut self,
		name: &str,
		result: Option<Machine>,
		inputs: &[Word],
	) -> Option<Word> {
		let symbol = format!("@fa_{}", snake_case(name));
		let answer = match result {
			Some(machine) => format!("{}{machine}", extension(machine)),
			None => "void".into(),
		};
		let types = inputs.iter().map(|input| input.machine.to_string());
		let declaration = format!("declare {answer} {symbol}({}) nounwind", list(types));
		self.module.declare_symbol(&symbol, declaration);
		let inputs = inputs.iter().map(|input| {
			let extension = extension(input.machine);
			format!("{} {extension}{}", input.machine, input.name)
		});
		let call = format!("call {answer} {symbol}({})", list(inputs));
		match result {
			Some(machine) => Some(self.result(machine, call)),
			None => {
				self.emit(call);
				None
			}
		}
	}

	/// Suspends the coroutine when the runtime will resume it, then ends the call.
	fn wait_if(&mut self, waits: &Word) {
		let [suspend, end, cancelled] = [(); 3].map(|()| self.label());
		self.branch(waits, &suspend, &end);
		self.place(&suspend);
		self.suspend(&cancelled);
		self.jump(&end);
		self.place(&cancelled);
		self.free_frame();
		self.place(&end);
		self.return_status(&Word::null());
	}
}

fn snake_case(name: &str) -> String {
	let mut text = String::new();
	for character in name.chars() {
		if character.is_ascii_uppercase() {
			text.push('_');
		}
		text.push(character.to_ascii_lowercase());
	}
	text
}
