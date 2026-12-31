//! The JavaScript generator of Fa. `design/javascript-output.md` specifies its output.

mod foreign;
mod helpers;
mod names;
mod observers;
mod page;
mod platform;
mod presentation;
mod printer;
mod tasks;
mod translate;
mod tree;
mod unsupported;
mod workers;

use fa_ir::Program;
use fa_parallel::{BATCH, in_parallel};

pub use unsupported::{Refused, Unsupported};

pub enum Style {
	/// The direct translation of section 3 of the specification.
	Direct,
	/// The direct translation, then the presentation of section 4.
	Presented,
}

/// What runs the JavaScript.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Host {
	Bun,
	/// The script of a page, which can hold a display.
	Page,
}

/// Generates the JavaScript module of a program that passed `fa_ir::validate`.
pub fn generate(program: &Program, style: Style) -> Result<String, Unsupported> {
	generate_for(program, style, Host::Bun)
}

pub fn generate_for(program: &Program, style: Style, host: Host) -> Result<String, Unsupported> {
	unsupported::check(program)?;
	let program = &translate::with_entry_error(program);
	let mut module = translate::module(program);
	if let Style::Presented = style {
		let present = |function: &mut tree::Function| {
			let body = std::mem::take(&mut function.body);
			let tree = tree::Function { body, ..*function };
			*function = presentation::present(program.function(function.id), tree);
		};
		in_parallel(module.functions.chunks_mut(BATCH), |functions| {
			functions.iter_mut().for_each(present);
		});
		present(&mut module.top_level);
	}
	let names = names::Names::of(program, &module);
	let text = printer::print(&module, program, &names, host);
	Ok(match host {
		Host::Bun => text,
		Host::Page => page::script(program, &text),
	})
}
