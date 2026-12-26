//! A check after an earlier one of the same sources must give the program of a check alone, even
//! when it takes every function from the earlier one.

use std::fs;
use std::path::Path;

use fa_checker::{Recheck, Target, check_after};
use fa_codebase_parser::{Codebase, Layout};
use fa_conformance::on_every_core;
use fa_lowering::{Lowered, lower_after};

#[test]
fn every_program_is_the_same_with_the_functions_of_an_earlier_build() {
	let mut programs = Vec::new();
	for level in fa_conformance::levels() {
		programs.extend(fa_conformance::programs(&level));
	}
	let results = on_every_core(&programs, |path| {
		let result = std::panic::catch_unwind(|| recall(path));
		let result = result.unwrap_or_else(|_| Err("the compiler stops".to_owned()));
		result.map_err(|message| format!("{}: {message}", path.display()))
	});
	let recalled: usize = results.iter().flatten().sum();
	let failures: Vec<_> = results.into_iter().filter_map(Result::err).collect();
	assert!(
		failures.is_empty(),
		"{}\n{}",
		failures.len(),
		failures.join("\n\n")
	);
	assert!(
		recalled > 1000,
		"only {recalled} functions came from an earlier build"
	);
}

/// Gives how many functions came from the first build.
fn recall(path: &Path) -> Result<usize, String> {
	let source = fs::read_to_string(path).map_err(|error| error.to_string())?;
	let file = path.file_name().unwrap().to_str().unwrap();
	let codebase = Codebase::from_paths(Layout::Standalone, [file], Some(file));
	let mut recalled = 0;
	for target in [Target::JavaScript, Target::Native] {
		let files = fa_parser::parse_files(&[(file, &source)]);
		if files.tree.has_errors() {
			return Ok(0);
		}
		let check = |previous| {
			let result = check_after(previous, &files, &codebase, &[0], 0, target);
			result.unwrap_or_else(|_| panic!("one file"))
		};
		let lower = |previous: Option<&Lowered>, recheck: &Recheck| {
			let program = recheck.checked.program.as_ref()?;
			lower_after(previous, program, file, &files.tree.source_map, true).ok()
		};
		let first = check(None);
		let Some(memory) = &first.memory else {
			continue;
		};
		let Some(before) = lower(None, &first) else {
			continue;
		};
		let second = check(Some(memory));
		if second.checked.diagnostics != first.checked.diagnostics {
			return Err(format!(
				"diagnostics differ:\n{:?}\n{:?}",
				first.checked.diagnostics, second.checked.diagnostics
			));
		}
		let after = lower(Some(&before), &second).ok_or("the second program is refused")?;
		let (before, after) = (before.program.to_string(), after.program.to_string());
		if before != after {
			return Err(difference(&before, &after));
		}
		let functions = &second.checked.program.as_ref().unwrap().functions;
		recalled += functions
			.iter()
			.filter(|function| function.is_reused)
			.count();
	}
	Ok(recalled)
}

fn difference(before: &str, after: &str) -> String {
	let lines = before.lines().zip(after.lines());
	let first = lines
		.enumerate()
		.find(|(_, (before, after))| before != after);
	format!("programs differ: {first:?}")
}
