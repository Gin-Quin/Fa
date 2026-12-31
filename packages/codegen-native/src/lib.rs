//! The native engine of Fa. `design/native-code.md` specifies its output.

mod arrays;
mod big_integers;
mod calls;
mod cleanup;
mod closures;
mod comparison;
mod convention;
mod coroutines;
mod entry;
mod floats;
mod foreign;
mod function;
mod growing_arrays;
mod hashes;
mod integers;
mod layout;
mod llvm;
mod module;
mod observers;
mod parallel;
mod places;
mod platform;
mod printing;
mod recursive;
mod references;
mod runtime;
mod strings;
mod tables;
mod tasks;
mod toolchain;
mod type_functions;
mod unsupported;
mod values;
mod variadic;
mod workers;

use fa_ir::{FunctionId, Program, Statement};
use fa_parallel::in_parallel;

use module::Module;
pub use toolchain::{Failure, Linker, Options};
pub use unsupported::Unsupported;

/// Generates the LLVM IR of a program that passed `fa_ir::validate`.
pub fn generate(program: &Program) -> Result<String, Unsupported> {
	write(program, None, has_threads(program))
}

/// Generates the unit of each file of a program, from the signatures of the functions of the
/// others.
pub fn generate_units(program: &Program) -> Result<Vec<String>, Unsupported> {
	let has_threads = has_threads(program);
	let write = |file| write(program, Some(file), has_threads);
	let units = in_parallel(files(program), write);
	units.into_iter().collect()
}

/// The files that declare the functions of a program.
fn files(program: &Program) -> Vec<&str> {
	let mut files: Vec<&str> = Vec::new();
	for function in &program.functions {
		if !files.contains(&function.file.as_str()) {
			files.push(&function.file);
		}
	}
	files
}

/// Whether several threads run a part of the program.
fn has_threads(program: &Program) -> bool {
	let mut statements = (program.functions.iter()).flat_map(|f| f.body.all_statements());
	statements.any(|statement| {
		let is_parallel = matches!(
			statement,
			Statement::Loop {
				parallel: Some(_),
				..
			}
		);
		is_parallel || statement.start().is_some_and(|start| start.is_action)
	})
}

fn write(program: &Program, file: Option<&str>, has_threads: bool) -> Result<String, Unsupported> {
	let mut module = Module::new(program, file, has_threads);
	for (index, function) in program.functions.iter().enumerate() {
		if module.contains(function) {
			let id = FunctionId(index as u32);
			function::write(&mut module, id)?;
			tasks::write_discard(&mut module, id)?;
		}
	}
	if module.contains(program.function(program.entry)) {
		entry::write(&mut module)?;
	}
	Ok(module.to_string())
}
