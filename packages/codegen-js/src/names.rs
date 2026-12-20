//! The JavaScript names of the functions and the locals of a program.

use std::collections::HashSet;

use fa_ir::{FunctionId, LocalId, Program};

use crate::helpers;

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
const GLOBALS: [&str; 8] = [
	"console",
	"process",
	"BigInt",
	"String",
	"Number",
	"Array",
	"Math",
	"RangeError",
];

pub struct Names {
	functions: Vec<String>,
	locals: Vec<Vec<String>>,
}

impl Names {
	pub fn of(program: &Program) -> Names {
		let mut taken: HashSet<String> = RESERVED
			.iter()
			.chain(&GLOBALS)
			.map(|name| name.to_string())
			.collect();
		taken.extend(helpers::NAMES.iter().map(|name| name.to_string()));
		let functions: Vec<String> = program
			.functions
			.iter()
			.map(|function| free(&function.name, &taken))
			.collect();
		taken.extend(functions.iter().cloned());
		let locals = program
			.functions
			.iter()
			.map(|function| {
				function
					.locals
					.iter()
					.map(|local| free(&local.name, &taken))
					.collect()
			})
			.collect();
		Names { functions, locals }
	}

	pub fn function(&self, function: FunctionId) -> &str {
		&self.functions[function.index()]
	}

	pub fn local(&self, function: FunctionId, local: LocalId) -> &str {
		&self.locals[function.index()][local.index()]
	}
}

/// `name.1` becomes `name$1` and `%0` becomes `$0`. No identifier of Fa contains `$`, so a name
/// that meets a taken one is freed by `$` at its end.
fn free(name: &str, taken: &HashSet<String>) -> String {
	let mut written = match name.strip_prefix('%') {
		Some(rest) => format!("${rest}"),
		None => name.replace('.', "$"),
	};
	while taken.contains(&written) {
		written.push('$');
	}
	written
}
