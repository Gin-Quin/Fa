//! The native engine of Fa. `design/native-code.md` specifies its output.

mod arrays;
mod big_integers;
mod calls;
mod cleanup;
mod closures;
mod comparison;
mod convention;
mod entry;
mod floats;
mod function;
mod growing_arrays;
mod hashes;
mod integers;
mod layout;
mod llvm;
mod module;
mod places;
mod printing;
mod recursive;
mod references;
mod runtime;
mod strings;
mod tables;
mod toolchain;
mod type_functions;
mod unsupported;
mod values;
mod variadic;

use std::path::Path;

use fa_ir::{FunctionId, Program};

use module::Module;
pub use toolchain::{Failure, Options, link};
pub use unsupported::Unsupported;

/// Generates the LLVM IR of a program that passed `fa_ir::validate`.
pub fn generate(program: &Program) -> Result<String, Unsupported> {
	write(program, None)
}

/// Generates the unit of each file of a program, from the signatures of the functions of the
/// others.
pub fn generate_units(program: &Program) -> Result<Vec<String>, Unsupported> {
	let mut files: Vec<&str> = Vec::new();
	for function in &program.functions {
		if !files.contains(&function.file.as_str()) {
			files.push(&function.file);
		}
	}
	let units = files.into_iter().map(|file| write(program, Some(file)));
	units.collect()
}

fn write(program: &Program, file: Option<&str>) -> Result<String, Unsupported> {
	let mut module = Module::new(program, file);
	for (index, function) in program.functions.iter().enumerate() {
		if module.contains(function) {
			function::write(&mut module, FunctionId(index as u32))?;
		}
	}
	if module.contains(program.function(program.entry)) {
		entry::write(&mut module)?;
	}
	Ok(module.to_string())
}

/// Compiles and links a program. A development build compiles its units at the same time, and
/// LLVM optimizes a program as a whole.
pub fn build(program: &Program, options: Options, executable: &Path) -> Result<(), Failure> {
	let units = if options.optimize {
		generate(program).map(|program| vec![program])
	} else {
		generate_units(program)
	};
	link(&units.map_err(Failure::Unsupported)?, options, executable)
}
