//! A program for a page: section 3.9 of `design/javascript-output.md`. The files of its renderer
//! stand before it, outside its block, so that no name of the program hides one of the page.

use std::fmt::Write;
use std::sync::Arc;

use fa_ir::{Function, Platform, PlatformFile, Program, Type};

/// What the files of a renderer need, beside those that the program always has.
pub const NAMES: [&str; 5] = ["$elements", "$event", "$received", "$close", "clearTimeout"];

const PROCESS: &str = r#"const process = {
	argv: [],
	exit(status) {
		throw new Error(`The program stopped with the status ${status}`);
	}
};
"#;

/// An event during a turn waits for its end, so it never sees half of a change. A value of the page
/// can be `null`, and an array or an object of the page stays its own.
const EVENTS: &str = r#"function $event(call) {
	return (...values) => {
		$wake(new $Task(call, values.map($received)));
		$tasks.turns();
	};
}

function $received(value) {
	if (value === null || value === undefined) return undefined;
	if (Array.isArray(value)) return value.map($received);
	if (Object.getPrototypeOf(value) !== Object.prototype) return value;
	return Object.fromEntries(Object.entries(value).map(([name, value]) => [name, $received(value)]));
}
"#;

fn platforms(program: &Program) -> impl Iterator<Item = &Platform> {
	let functions = program.functions.iter();
	functions.filter_map(|function| function.platform.as_ref())
}

/// The files of the platform that the program needs, each once.
fn files(program: &Program) -> Vec<&PlatformFile> {
	let mut files: Vec<&PlatformFile> = Vec::new();
	for Platform { file, .. } in platforms(program) {
		if !files
			.iter()
			.any(|known| Arc::ptr_eq(&known.text, &file.text) || known == &file)
		{
			files.push(file);
		}
	}
	files.sort_by(|left, right| left.path.cmp(&right.path));
	files
}

/// The constant that holds the functions of a file.
fn constant(program: &Program, file: &PlatformFile) -> String {
	let position = files(program).iter().position(|known| *known == file);
	format!("$file{}", position.expect("a file of the program"))
}

/// What a function of the platform receives. The program names an element by its number.
pub fn function(program: &Program, name: &str, function: &Function) -> Option<String> {
	let Platform { file, name: export } = function.platform.as_ref()?;
	let given = format!("{}.{export}", constant(program, file));
	let locals = function.parameters().iter();
	let types: Vec<_> = locals.map(|local| &local.value_type).collect();
	let names: Vec<_> = (0..types.len())
		.map(|index| format!("value{index}"))
		.collect();
	let code = match export.as_str() {
		"create" => format!("$elements.set(value0, {given}());"),
		"destroy" if !file.exports.contains(export) => "$elements.delete(value0);".to_owned(),
		"destroy" => format!("{given}($elements.get(value0));\n\t$elements.delete(value0);"),
		"insert" | "remove" => elements(&names, &given),
		"display" if file.is_renderer => elements(&names, &given),
		_ => {
			let values = names
				.iter()
				.zip(&types)
				.skip(1)
				.map(|(name, ty)| argument(name, ty));
			let values = Vec::from_iter(values).join(", ");
			format!("{given}($elements.get(value0), {values});")
		}
	};
	Some(format!(
		"function {name}({}) {{\n\t{code}\n}}\n",
		names.join(", ")
	))
}

/// A call that only receives elements.
fn elements(names: &[String], function: &str) -> String {
	let elements = names.iter().map(|name| format!("$elements.get({name})"));
	format!("{function}({});", Vec::from_iter(elements).join(", "))
}

/// A function of the program receives values of the page, in a task when it gives nothing.
fn argument(name: &str, ty: &Type) -> String {
	let signature = ty.alternatives().iter().find_map(|ty| match ty {
		Type::Function(signature) => Some(signature),
		_ => None,
	});
	let Some(signature) = signature else {
		return name.to_owned();
	};
	let call = match signature.result {
		Type::Void => format!("$event({name})"),
		_ => format!("(...values) => {name}(...values.map($received))"),
	};
	match ty {
		Type::Function(_) => call,
		_ => format!("{name} && ({call})"),
	}
}

/// The function that starts the platform of the renderer.
pub fn start(program: &Program) -> Option<String> {
	let renderer = files(program).into_iter().find(|file| file.is_renderer)?;
	Some(format!("{}.start", constant(program, renderer)))
}

/// The script of the page, given the sections of the program.
pub fn script(program: &Program, sections: &str) -> String {
	let mut text = format!("\"use strict\";\n{{\n{PROCESS}\n");
	for (index, file) in files(program).into_iter().enumerate() {
		let exports = file.exports.join(", ");
		let _ = writeln!(text, "// {}\nconst $file{index} = (() => {{", file.path);
		for line in file.text.lines() {
			let _ = writeln!(text, "{}", line.strip_prefix("export ").unwrap_or(line));
		}
		let _ = writeln!(text, "return {{ {exports} }};\n}})();\n");
	}
	if platforms(program).next().is_some() {
		text.push_str("const $elements = new Map();\n");
		// They call the runtime of the tasks, which the block of the program holds.
		return format!("{text}{{\n{sections}\n{EVENTS}}}\n}}\n");
	}
	format!("{text}{{\n{sections}}}\n}}\n")
}
