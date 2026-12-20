//! The JavaScript generator of Fa. `design/javascript-output.md` specifies its output.

mod helpers;
mod names;
mod presentation;
mod printer;
mod translate;
mod tree;
mod unsupported;

use fa_ir::Program;

pub use unsupported::{Refused, Unsupported};

pub enum Style {
	/// The direct translation of section 3 of the specification.
	Direct,
	/// The direct translation, then the presentation of section 4.
	Presented,
}

/// Generates the JavaScript module of a program that passed `fa_ir::validate`.
pub fn generate(program: &Program, style: Style) -> Result<String, Unsupported> {
	unsupported::check(program)?;
	let program = &translate::with_entry_error(program);
	let mut module = translate::module(program);
	if let Style::Presented = style {
		let present = |function: tree::Function| {
			presentation::present(program.function(function.id), function)
		};
		module.functions = module.functions.into_iter().map(present).collect();
		module.top_level = present(module.top_level);
	}
	Ok(printer::print(&module, program, &names::Names::of(program)))
}
