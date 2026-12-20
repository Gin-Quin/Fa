use std::fs;
use std::path::Path;

use fa_conformance::Run;

#[test]
fn the_interpreter_runs_every_shared_program() {
	for folder in fa_conformance::ir_levels() {
		check_folder(&folder);
	}
}

#[test]
fn the_interpreter_runs_programs_with_integers_beyond_int53() {
	check_folder(Path::new("tests/programs"));
}

fn check_folder(folder: &Path) {
	let mut paths: Vec<_> = fs::read_dir(folder)
		.unwrap()
		.map(|entry| entry.unwrap().path())
		.filter(|path| path.extension().is_some_and(|extension| extension == "ir"))
		.collect();
	assert!(!paths.is_empty(), "no programs in {}", folder.display());
	paths.sort();
	for path in paths {
		check_program(&path);
	}
}

fn check_program(path: &Path) {
	let source = fs::read_to_string(path).unwrap();
	let name = path.display();
	let expected = fa_conformance::expectations_of_lines(&source)
		.unwrap_or_else(|error| panic!("{name}: {error}"));
	let program = fa_ir::parse(&source).unwrap_or_else(|error| panic!("{name}: {error}"));
	fa_ir::validate(&program).unwrap_or_else(|errors| panic!("{name}: {errors:#?}"));
	let text: String = source
		.split_inclusive('\n')
		.skip_while(|line| line.starts_with("--"))
		.collect();
	assert_eq!(program.to_string(), text, "{name}: noncanonical program");
	assert!(
		expected.diagnostics.is_empty(),
		"{name}: unexpected diagnostic"
	);

	let mut output = Vec::new();
	let mut errors = Vec::new();
	let status = fa_interpreter::run(&program, &mut output, &mut errors);
	let run = Run {
		standard_output: String::from_utf8(output).unwrap(),
		standard_error: String::from_utf8(errors).unwrap(),
		exit: Some(status),
	};
	expected
		.compare(&run)
		.unwrap_or_else(|error| panic!("{name}: {error}"));
}
