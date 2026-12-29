//! The IR corpus shared by every engine: each program, compiled with and without optimization,
//! does what its comments announce.

mod support;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use fa_codegen_native::{Linker, Options, generate_units};
use fa_conformance::{Target, expectations_of_lines, run_executable};
use fa_ir::{Block, Libraries, Program};

#[test]
fn every_program_of_the_ir_corpus_runs_as_it_announces() {
	let programs: Vec<_> = (fa_conformance::ir_levels().iter())
		.flat_map(|level| support::programs(level))
		.collect();
	let results = fa_conformance::on_every_core(&programs, |path| {
		let text = fs::read_to_string(path).unwrap();
		match concerns_native_code(&text) {
			true => support::check(&text),
			false => Ok(()),
		}
	});

	let failures: Vec<_> = (programs.iter().zip(results))
		.filter_map(|(path, result)| Some(format!("{}: {}", path.display(), result.err()?)))
		.collect();
	assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

fn concerns_native_code(text: &str) -> bool {
	let expectations = expectations_of_lines(text).unwrap();
	expectations.concern(Target::Native)
}

/// The programs with several files, their text and their units.
fn programs_of_several_files() -> Vec<(PathBuf, String, Program, Vec<String>)> {
	let paths =
		(fa_conformance::ir_levels().into_iter()).flat_map(|level| support::programs(&level));
	let programs: Vec<_> = paths
		.filter_map(|path| {
			let text = fs::read_to_string(&path).unwrap();
			if !concerns_native_code(&text) {
				return None;
			}
			let program = support::parse(&text);
			let units = generate_units(&program).unwrap();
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
			for function in signatures.functions.iter_mut().map(Arc::make_mut) {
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
		let linked = Linker::default().link(units, Ok, options, &Libraries::default(), &executable);
		linked.unwrap_or_else(|failure| panic!("{failure}"));
		(expectations_of_lines(text).unwrap()).compare(&run_executable(&executable))
	});
	for ((path, ..), result) in programs.iter().zip(results) {
		result.unwrap_or_else(|difference| panic!("{}: {difference}", path.display()));
	}
}

#[test]
fn a_linker_compiles_a_unit_again_only_after_it_forgot_it() {
	let programs = programs_of_several_files();
	let [(.., first), (.., second), ..] = &programs[..] else {
		panic!("two programs");
	};
	let folder = tempfile::tempdir().unwrap();
	let mut linker = Linker::default();
	let mut compiled = |units: &[String]| {
		let executable = folder.path().join("program");
		let linked = linker.link(
			units.to_vec(),
			Ok,
			Options::default(),
			&Libraries::default(),
			&executable,
		);
		linked.unwrap_or_else(|failure| panic!("{failure}"));
		linker.compiled
	};
	assert_eq!(compiled(first), first.len());
	assert_eq!(compiled(first), 0);
	assert_eq!(compiled(second), second.len());
	assert_eq!(compiled(first), 0);
	for _ in 0..10 {
		assert_eq!(compiled(second), 0);
	}
	assert_eq!(compiled(first), first.len());
}
