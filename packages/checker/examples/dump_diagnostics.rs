//! Prints the diagnostics of programs of one file, to compare them with those of the compiler
//! written in Fa: `dump_diagnostics <file or folder>...`.

use std::path::{Path, PathBuf};
use std::{env, fs};

use fa_checker::{Severity, Target, check_file};
use fa_parser::SourceMap;

fn main() {
	let paths = env::args().skip(1).map(PathBuf::from);
	let programs: Vec<PathBuf> = paths
		.flat_map(|path| match path.is_dir() {
			true => fa_conformance::programs(&path),
			false => vec![path],
		})
		.collect();
	for answer in fa_conformance::on_every_core(&programs, |path| answer(path)) {
		println!("{answer}");
	}
}

fn answer(path: &Path) -> String {
	let source =
		fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
	let tree = fa_parser::parse(&source);
	let target = match fa_conformance::expectations(&tree) {
		Ok(expected) if !expected.concern(fa_conformance::Target::Bun) => Target::Native,
		_ => Target::Bun,
	};
	let checked = check_file(&tree, target, &path.to_string_lossy());
	let place = |offset| place(&tree.source_map, offset);
	let mut lines = vec![format!("== {}", path.display())];
	for diagnostic in tree.diagnostics.iter().chain(&checked.diagnostics) {
		let severity = match diagnostic.severity {
			Severity::Error => "error",
			Severity::Warning => "warning",
		};
		let code = diagnostic
			.code
			.map_or_else(String::new, |code| format!("[{code}]"));
		let start = place(diagnostic.span.start);
		lines.push(format!("{start}: {severity}{code}: {}", diagnostic.message));
		for (span, message) in &diagnostic.related {
			lines.push(format!("  {}: {message}", place(span.start)));
		}
	}
	let outcome = match checked.program {
		Some(_) => "a program",
		None => "no program",
	};
	lines.push(outcome.to_owned());
	lines.join("\n")
}

fn place(source_map: &SourceMap, offset: usize) -> String {
	let (line, column) = source_map.line_col(offset).unwrap_or_default();
	format!("{}:{}", line + 1, column + 1)
}
