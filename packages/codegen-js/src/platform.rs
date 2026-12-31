//! The files written in the language of the platform: section 3.11 of `design/javascript-output.md`.

use std::collections::BTreeSet;
use std::fmt::Write;

use fa_ir::{Function, Platform, PlatformFile, Program};

use crate::tasks;

/// The files that the program needs, each once.
pub fn needed(program: &Program) -> Vec<&PlatformFile> {
	let mut files: Vec<&PlatformFile> = Vec::new();
	for file in program.functions.iter().filter_map(|f| f.platform_file()) {
		if !files.contains(&file) {
			files.push(file);
		}
	}
	files.sort_by_key(|file| (&file.path, file.package));
	files
}

/// The constant that holds the functions of a file.
pub fn constant(program: &Program, file: &PlatformFile) -> String {
	let position = needed(program).iter().position(|known| *known == file);
	format!("$file{}", position.expect("a file of the program"))
}

/// The declarations of these constants. The files of the elements need a document, which the
/// other lanes of a page don't have.
pub fn files(program: &Program, has_lanes: bool) -> String {
	let mut text = String::new();
	let elsewhere: Vec<_> = (program.functions.iter())
		.filter_map(|function| Some(&function.platform()?.file))
		.collect();
	for (index, file) in needed(program).into_iter().enumerate() {
		let exports = file.exports.join(", ");
		let in_page = match has_lanes && !elsewhere.contains(&file) {
			true => "$lane > 0 ? {} : ",
			false => "",
		};
		let _ = writeln!(
			text,
			"// {}\nconst $file{index} = {in_page}(() => {{",
			file.path
		);
		text.push_str(&file.text);
		let _ = writeln!(text, "\nreturn {{ {exports} }};\n}})();\n");
	}
	text
}

/// The words of these files. A function of the program with one of these names would hide what the
/// file means.
pub fn words(program: &Program) -> BTreeSet<String> {
	let is_part = |character: char| character.is_alphanumeric() || "_$".contains(character);
	let texts = needed(program).into_iter().map(|file| &file.text);
	let words = texts.flat_map(|text| text.split(move |character| !is_part(character)));
	words.map(str::to_owned).collect()
}

/// A function that the file gives. One that can wait also receives a signal, and gives a promise.
pub fn function(program: &Program, name: &str, function: &Function) -> Option<String> {
	let Platform { file, name: export } = function.platform()?;
	let given = format!("{}.{export}", constant(program, file));
	let values = (0..function.parameter_count).map(|index| format!("value{index}"));
	let mut values = Vec::from_iter(values);
	let parameters = values.join(", ");
	values.extend(function.is_async.then(|| "signal".to_owned()));
	let call = format!("{given}({})", values.join(", "));
	Some(match function.is_async {
		false => format!("function {name}({parameters}) {{\n\treturn {call};\n}}\n"),
		true => {
			let external = tasks::name(tasks::Helper::External);
			format!(
				"function* {name}({parameters}) {{\n\treturn yield* {external}(signal => {call});\n}}\n"
			)
		}
	})
}
