//! The native engine of Fa. `design/native-code.md` specifies its output.

mod arrays;
mod calls;
mod comparison;
mod convention;
mod function;
mod layout;
mod llvm;
mod module;
mod numbers;
mod places;
mod printing;
mod runtime;
mod strings;
mod toolchain;
mod type_functions;
mod unsupported;
mod values;

use std::path::Path;

use fa_ir::{FunctionId, Program};

pub use toolchain::{Failure, Options};
pub use unsupported::Unsupported;

/// Generates the LLVM IR of a program that passed `fa_ir::validate`.
pub fn generate(program: &Program) -> Result<String, Unsupported> {
	if !program.tests.is_empty() || !program.modules.is_empty() {
		return Err(Unsupported("tests and module values".into()));
	}
	let mut module = module::Module::new(program);
	for index in 0..program.functions.len() {
		function::write(&mut module, FunctionId(index as u32))?;
	}
	function::write_entry(&mut module)?;
	Ok(module.to_string())
}

/// Compiles and links a program.
pub fn build(program: &Program, options: Options, executable: &Path) -> Result<(), Failure> {
	let module = generate(program).map_err(Failure::Unsupported)?;
	toolchain::link(&module, options, executable)
}
