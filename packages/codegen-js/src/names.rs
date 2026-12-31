//! The JavaScript names of the functions and the locals of a program.

use std::collections::{BTreeSet, HashSet};

use fa_ir::{FunctionId, Kind, LocalId, Program, Record, Type};

use crate::{foreign, helpers, observers, page, platform, tasks, tree, workers};

/// The reserved words of ECMAScript (keywords, future reserved words, the words reserved in
/// strict mode, `await`), and the names a module cannot bind or should not hide.
const RESERVED: [&str; 51] = [
	"await",
	"break",
	"case",
	"catch",
	"class",
	"const",
	"continue",
	"debugger",
	"default",
	"delete",
	"do",
	"else",
	"enum",
	"export",
	"extends",
	"false",
	"finally",
	"for",
	"function",
	"if",
	"import",
	"in",
	"instanceof",
	"new",
	"null",
	"return",
	"super",
	"switch",
	"this",
	"throw",
	"true",
	"try",
	"typeof",
	"var",
	"void",
	"while",
	"with",
	"yield",
	"implements",
	"interface",
	"let",
	"package",
	"private",
	"protected",
	"public",
	"static",
	"arguments",
	"eval",
	"undefined",
	"NaN",
	"Infinity",
];

/// The globals the output reads, `Number` and `RangeError` included because the helpers read
/// them.
const GLOBALS: [&str; 15] = [
	"console",
	"process",
	"BigInt",
	"String",
	"Number",
	"Array",
	"Object",
	"ArrayBuffer",
	"Uint8Array",
	"TextEncoder",
	"TextDecoder",
	"TypeError",
	"Math",
	"RangeError",
	"Intl",
];

/// Visit each record that a value of this type can hold, down to the recursive members.
fn visit_records<'a>(value_type: &'a Type, visit: &mut impl FnMut(Record<'a>)) {
	for record in value_type
		.alternatives()
		.iter()
		.filter(|ty| !matches!(ty, Type::Recursive(_)))
		.flat_map(Type::records)
	{
		visit(record);
		for (_, value_type) in record.slots(1) {
			visit_records(value_type, visit);
		}
	}
}

pub fn visit_program_records<'a>(program: &'a Program, visit: &mut impl FnMut(Record<'a>)) {
	for definition in program.layouts.definitions() {
		visit_records(definition, visit);
	}
	for function in &program.functions {
		visit_records(&function.result, visit);
		for local in &function.locals {
			visit_records(&local.value_type, visit);
		}
	}
}

pub struct Names {
	tags: Vec<String>,
	functions: Vec<String>,
	locals: Vec<Vec<String>>,
}

impl Names {
	pub fn of(program: &Program, module: &tree::Module) -> Names {
		let mut taken: HashSet<String> = RESERVED
			.iter()
			.chain(&GLOBALS)
			.map(|name| name.to_string())
			.collect();
		taken.insert("$modules".to_owned());
		taken.extend(helpers::NAMES.iter().map(|name| name.to_string()));
		if module.uses_tasks {
			let names = tasks::NAMES
				.iter()
				.chain(&tasks::GLOBALS)
				.chain(&page::NAMES);
			taken.extend(names.map(|name| name.to_string()));
		}
		if workers::are_used(program) {
			taken.extend(workers::GLOBALS.map(str::to_owned));
		}
		if module.uses_observers {
			taken.extend(observers::names().map(str::to_owned));
		}
		if program.calls_c() {
			taken.extend(foreign::NAMES.map(str::to_owned));
		}
		taken.extend(platform::words(program));
		let functions: Vec<String> = program
			.functions
			.iter()
			.map(|function| free(&function.name, |name| taken.contains(name)))
			.collect();
		taken.extend(functions.iter().cloned());
		let locals = program
			.functions
			.iter()
			.map(|function| {
				function
					.locals
					.iter()
					.map(|local| free(&local.name, |name| taken.contains(name)))
					.collect()
			})
			.collect();
		let mut tags = BTreeSet::new();
		visit_program_records(program, &mut |record| {
			if let Kind::Tagged(tag) = record.kind() {
				tags.insert(tag.into());
			}
		});
		Names {
			functions,
			locals,
			tags: tags.into_iter().collect(),
		}
	}

	pub fn tag(&self, name: &str) -> usize {
		self.tags
			.binary_search_by(|tag| tag.as_str().cmp(name))
			.expect("declared tag")
	}

	pub fn function(&self, function: FunctionId) -> &str {
		&self.functions[function.index()]
	}

	/// A generated binding must keep the surrounding locals and functions visible.
	pub fn parameter(&self, function: FunctionId, name: &str, depth: usize) -> String {
		let name = if depth == 0 {
			name.into()
		} else {
			format!("{name}{depth}")
		};
		free(&name, |name| {
			self.locals[function.index()].contains(name) || self.functions.contains(name)
		})
	}

	pub fn local(&self, function: FunctionId, local: LocalId) -> &str {
		&self.locals[function.index()][local.index()]
	}
}

/// `name.1` becomes `name$1`, `%0` becomes `$0` and `%call.1` becomes `$call$1`. No identifier of Fa contains `$`, so a name
/// that meets a taken one is freed by `$` at its end.
fn free(name: &str, taken: impl Fn(&String) -> bool) -> String {
	let mut written = name.replace(['%', '.'], "$");
	while taken(&written) {
		written.push('$');
	}
	written
}
