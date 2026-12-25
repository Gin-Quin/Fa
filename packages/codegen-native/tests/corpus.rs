//! The IR corpus shared by every engine: each program, compiled with and without optimization,
//! does what its comments announce.
//!
//! `pending.txt` lists the programs that the generator still refuses. With `UPDATE_PENDING=1`,
//! the test writes the list instead: it only ever gets shorter.

mod support;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::{env, fs};

use fa_codegen_native::{Failure, Options, generate_units, link};
use fa_conformance::{Target, expectations_of_lines, run_executable};
use fa_ir::{Block, Program};

#[test]
fn every_program_of_the_ir_corpus_runs_as_it_announces() {
	let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pending.txt");
	let pending = fs::read_to_string(&file).unwrap();
	let pending: BTreeSet<_> = pending.lines().map(str::to_string).collect();
	let programs: Vec<_> = (fa_conformance::ir_levels().iter())
		.flat_map(|level| support::programs(level))
		.collect();
	let results = fa_conformance::on_every_core(&programs, |path| {
		let text = fs::read_to_string(path).unwrap();
		let expectations = expectations_of_lines(&text).unwrap();
		if expectations.concern(Target::Native) {
			support::check(&text)
		} else {
			Ok(())
		}
	});

	let mut refused = BTreeSet::new();
	let mut failures = Vec::new();
	for (path, result) in programs.iter().zip(results) {
		let name: Vec<_> = path
			.iter()
			.rev()
			.take(2)
			.map(|part| part.to_string_lossy())
			.collect();
		let name = format!("{}/{}", name[1], name[0]);
		match result {
			Ok(()) => {}
			Err(Failure::Unsupported(reason)) => {
				if !pending.contains(&name) {
					failures.push(format!("{name}: {reason}"));
				}
				refused.insert(name);
			}
			Err(failure) => failures.push(format!("{name}: {failure}")),
		}
	}
	if env::var_os("UPDATE_PENDING").is_some_and(|value| value == "1") {
		let lines: String = refused.iter().map(|name| format!("{name}\n")).collect();
		fs::write(&file, lines).unwrap();
	} else {
		let working = pending.difference(&refused);
		failures.extend(working.map(|name| format!("{name}: runs, remove it from `pending.txt`")));
	}
	assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// The programs with several files, their text and their units.
fn programs_of_several_files() -> Vec<(PathBuf, String, Program, Vec<String>)> {
	let paths =
		(fa_conformance::ir_levels().into_iter()).flat_map(|level| support::programs(&level));
	let programs: Vec<_> = paths
		.filter_map(|path| {
			let text = fs::read_to_string(&path).unwrap();
			let program = support::parse(&text);
			let units = generate_units(&program).ok()?;
			(units.len() > 1).then_some((path, text, program, units))
		})
		.collect();
	assert!(programs.len() > 10);
	programs
}

#[test]
fn a_unit_needs_only_the_signatures_of_the_others() {
	for (path, _, program, units) in programs_of_several_files() {
		let mut files: Vec<_> = program
			.functions
			.iter()
			.map(|function| &function.file)
			.collect();
		files.dedup();
		for (index, file) in files.into_iter().enumerate() {
			let mut signatures = program.clone();
			for function in &mut signatures.functions {
				if function.file != *file {
					function.locals.truncate(function.parameter_count);
					function.body = Block::default();
				}
			}
			let alone = &generate_units(&signatures).unwrap()[index];
			assert_eq!(*alone, units[index], "{}: {file}", path.display());
		}
	}
}

#[test]
fn units_link_in_any_order() {
	let programs = programs_of_several_files();
	let results = fa_conformance::on_every_core(&programs, |(_, text, _, units)| {
		let folder = tempfile::tempdir().unwrap();
		let executable = folder.path().join("program");
		let units: Vec<_> = units.iter().rev().cloned().collect();
		let options = Options {
			optimize: false,
			checked: true,
		};
		link(&units, options, &executable).unwrap_or_else(|failure| panic!("{failure}"));
		(expectations_of_lines(text).unwrap()).compare(&run_executable(&executable))
	});
	for ((path, ..), result) in programs.iter().zip(results) {
		result.unwrap_or_else(|difference| panic!("{}: {difference}", path.display()));
	}
}
