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

/// Fewer units write and optimize fewer times the functions of the types that they share, but a
/// machine with more cores than units waits for the last ones.
const OPTIMIZED_UNITS: usize = 32;

/// Generates the LLVM IR of a program that passed `fa_ir::validate`.
pub fn generate(program: &Program) -> Result<String, Unsupported> {
	write(program, None, &Overview::of(program))
}

/// Generates the unit of each file of a program, from the signatures of the functions of the
/// others.
pub fn generate_units(program: &Program) -> Result<Vec<String>, Unsupported> {
	let overview = Overview::of(program);
	let write = |files| write(program, Some(files), &overview);
	let units = in_parallel(units(program, false), write);
	units.into_iter().collect()
}

/// The files of each unit of a program: one, or the neighbours that a large optimized build joins
/// in about [`OPTIMIZED_UNITS`] units with as many locals.
fn units(program: &Program, optimize: bool) -> Vec<HashSet<&str>> {
	let mut places: HashMap<&str, usize> = HashMap::new();
	let mut files: Vec<(&str, usize)> = Vec::new();
	for function in &program.functions {
		let place = *places.entry(&function.file).or_insert(files.len());
		if place == files.len() {
			files.push((&function.file, 0));
		}
		files[place].1 += 1 + function.locals.len();
	}
	let whole: usize = files.iter().map(|(_, size)| size).sum();
	let share = if optimize { whole / OPTIMIZED_UNITS } else { 0 };
	let mut units: Vec<HashSet<&str>> = Vec::new();
	let mut room = 0;
	for (file, size) in files {
		match units.last_mut() {
			Some(unit) if size <= room => {
				unit.insert(file);
				room -= size;
			}
			_ => {
				units.push(HashSet::from([file]));
				room = share.saturating_sub(size);
			}
		}
	}
	units
}

/// What each unit knows about the whole program.
struct Overview<'a> {
	has_threads: bool,
	has_tasks: bool,
	/// What names each function in the symbols, and how to call it.
	names: Vec<String>,
	conventions: Vec<Convention>,
	whole_objects: HashSet<&'a Type>,
	/// Each optional type of a parameter that its function changes, without `none`.
	present: HashMap<&'a Type, Type>,
}

impl<'a> Overview<'a> {
	fn of(program: &'a Program) -> Self {
		let names = symbol_names(program);
		Self {
			has_threads: has_threads(program),
			has_tasks: program.functions.iter().any(|function| function.is_async),
			conventions: (names.iter().zip(&program.functions))
				.map(|(name, function)| Convention::of(name, function))
				.collect(),
			names,
			whole_objects: whole_objects(program).collect(),
			present: present_types(program).collect(),
		}
	}

	/// The type of a place that can't hold `none`, for a parameter of this type.
	fn present(&'a self, optional: &Type) -> Option<&'a Type> {
		self.present.get(optional)
	}
}

/// The name of each function in the source, with its identity: the units that an edit does not change
/// keep the same symbols. A program that was read from its text has no identity, but the name of a
/// function ends with a number when others have the same one, as in `run.1`. LLVM gives such a name
/// to the copy of a function while it links two units, and would take one for the other: another sign
/// comes before the number.
fn symbol_names(program: &Program) -> Vec<String> {
	let identities = &program.identities.functions;
	let functions = program.functions.iter().enumerate();
	let names = functions.map(|(index, function)| match identities.get(index) {
		Some(identity) => {
			let name = function.name.split('.').next().unwrap_or_default();
			format!("{name}#{identity:x}")
		}
		None => function.name.replace('.', "#"),
	});
	names.collect()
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
	files: Option<HashSet<&'a str>>,
	overview: &'a Overview<'a>,
) -> Result<String, Unsupported> {
	let mut module = Module::new(program, files, overview);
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

#[cfg(test)]
mod tests {
	use super::*;

	/// How many files each unit has, when one of them has twenty locals.
	fn joined(files: usize, optimize: bool) -> Vec<usize> {
		let functions = (0..files).map(|index| {
			let locals = if index == 3 { 0..20 } else { 0..0 };
			let locals = locals.map(|local| format!("local %{local}: Boolean = false\n"));
			let locals: String = locals.collect();
			format!("file \"{index}.fa\"\nfunction f{index}(): Void {{\n{locals}}}\n")
		});
		let text = format!("entry f0\n{}", functions.collect::<String>());
		let program = fa_ir::parse(&text).unwrap();
		let units = units(&program, optimize);
		units.iter().map(HashSet::len).collect()
	}

	#[test]
	fn an_optimized_build_joins_the_files_of_a_large_program() {
		assert_eq!(joined(20, true), [1; 20]);
		assert_eq!(joined(300, false), [1; 300]);
		let large = joined(300, true);
		assert_eq!(large[..3], [3, 1, 10]);
		assert_eq!(large.iter().sum::<usize>(), 300);
	}
}
