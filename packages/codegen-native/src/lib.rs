//! The native engine of Fa. `design/native-code.md` specifies its output.

mod arrays;
mod big_integers;
mod calls;
mod cleanup;
mod closures;
mod columnars;
mod comparison;
mod convention;
mod copies;
mod coroutines;
mod entry;
mod floats;
mod foreign;
mod function;
mod growing_arrays;
mod hashes;
mod held;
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

use std::collections::{HashMap, HashSet};

use fa_ir::{FunctionId, Ownership, Program, Statement, Type};
use fa_parallel::in_parallel;

use columnars::whole_objects;
use convention::Convention;
use module::Module;
pub use toolchain::{Failure, Linker, Options};
pub use unsupported::Unsupported;

/// Generates the LLVM IR of a program that passed `fa_ir::validate`.
pub fn generate(program: &Program) -> Result<String, Unsupported> {
	write(program, None, &Overview::of(program))
}

/// Generates the unit of each file of a program, from the signatures of the functions of the
/// others.
pub fn generate_units(program: &Program) -> Result<Vec<String>, Unsupported> {
	let overview = Overview::of(program);
	let write = |file| write(program, Some(file), &overview);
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

/// What each unit knows about the whole program.
struct Overview<'a> {
	has_threads: bool,
	/// How to call each function.
	conventions: Vec<Convention>,
	whole_objects: HashSet<&'a Type>,
	/// Each optional type of a parameter that its function changes, without `none`.
	present: HashMap<&'a Type, Type>,
}

impl<'a> Overview<'a> {
	fn of(program: &'a Program) -> Self {
		Self {
			has_threads: has_threads(program),
			conventions: program
				.functions
				.iter()
				.map(|function| Convention::of(function))
				.collect(),
			whole_objects: whole_objects(program).collect(),
			present: present_types(program).collect(),
		}
	}

	/// The type of a place that can't hold `none`, for a parameter of this type.
	fn present(&'a self, optional: &Type) -> Option<&'a Type> {
		self.present.get(optional)
	}
}

fn present_types(program: &Program) -> impl Iterator<Item = (&Type, Type)> {
	let parameters = (program.functions.iter()).flat_map(|function| function.parameters());
	parameters
		.filter(|parameter| parameter.ownership == Ownership::Mutable)
		.filter_map(|parameter| Some((&parameter.value_type, parameter.value_type.present()?)))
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

fn write<'a>(
	program: &'a Program,
	file: Option<&'a str>,
	overview: &'a Overview<'a>,
) -> Result<String, Unsupported> {
	let mut module = Module::new(program, file, overview);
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
