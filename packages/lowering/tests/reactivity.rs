//! The reactivity pass on small programs: each one beside what the pass makes of it, which must
//! print what the first one announces.

use std::path::{Path, PathBuf};
use std::{env, fs};

use fa_conformance::Run;
use fa_ir::Program;

fn programs() -> Vec<PathBuf> {
	let files = fs::read_dir("tests/reactivity").unwrap();
	let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
	files.retain(|path| !path.to_string_lossy().ends_with(".observed.ir"));
	files.sort();
	assert!(!files.is_empty());
	files
}

fn read(path: &Path) -> (String, Program) {
	let name = path.display();
	let source = fs::read_to_string(path).unwrap();
	let program = fa_ir::parse(&source).unwrap_or_else(|error| panic!("{name}: {error}"));
	fa_ir::validate(&program).unwrap_or_else(|errors| panic!("{name}: {errors:#?}"));
	(source, program)
}

#[test]
fn each_program_gets_its_sources_its_reads_and_its_changes() {
	for path in programs() {
		let (_, program) = read(&path);
		let observed = fa_lowering::observe(&program).expect("an observer");
		let golden = path.with_extension("observed.ir");
		let text = observed.to_string();
		if env::var("UPDATE_GOLDEN").as_deref() == Ok("1") {
			fs::write(&golden, text).unwrap();
			continue;
		}
		let expected = fs::read_to_string(&golden).unwrap();
		let name = golden.display();
		assert!(text == expected, "{name} differs from:\n{text}");
	}
}

#[test]
fn each_observed_program_prints_what_the_source_announces() {
	let mut failures = Vec::new();
	for path in programs() {
		let name = path.display();
		let (source, program) = read(&path);
		let expected = fa_conformance::expectations_of_lines(&source).unwrap();
		let program = fa_lowering::observe(&program).expect("an observer");
		if let Err(errors) = fa_ir::validate(&program) {
			panic!("{name}: {errors:#?}\n{program}");
		}
		let (mut output, mut errors) = (Vec::new(), Vec::new());
		let status = fa_interpreter::run(&program, &mut output, &mut errors);
		let run = Run {
			standard_output: String::from_utf8(output).unwrap(),
			standard_error: String::from_utf8(errors).unwrap(),
			exit: Some(status),
		};
		if let Err(error) = expected.compare(&run) {
			failures.push(format!("{name}: {error}\n{program}"));
		}
	}
	assert!(failures.is_empty(), "{}", failures.join("\n"));
}
