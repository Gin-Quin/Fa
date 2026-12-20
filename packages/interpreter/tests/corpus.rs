use std::fs;
use std::path::Path;

#[test]
fn the_interpreter_runs_every_shared_program() {
	check_folder("../../conformance/ir/level-0");
}

#[test]
fn the_interpreter_respects_each_integer_range() {
	check_folder("tests/programs");
}

fn check_folder(folder: &str) {
	let mut paths: Vec<_> = fs::read_dir(folder)
		.unwrap()
		.map(|entry| entry.unwrap().path())
		.filter(|path| path.extension().is_some_and(|extension| extension == "ir"))
		.collect();
	assert!(!paths.is_empty(), "no programs in {folder}");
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
	let output = String::from_utf8(output).unwrap();
	let errors = String::from_utf8(errors).unwrap();
	let lines: String = expected
		.prints
		.iter()
		.map(|line| format!("{line}\n"))
		.collect();
	assert_eq!(
		output, lines,
		"{name}: standard output (standard error {errors:?})"
	);
	assert_eq!(
		status, expected.exit,
		"{name}: exit status (standard error {errors:?})"
	);
	if expected.stderr.is_empty() {
		assert!(
			errors.is_empty(),
			"{name}: unexpected standard error {errors:?}"
		);
	}
	for message in expected.stderr {
		assert!(
			errors.contains(&message),
			"{name}: missing {message:?} in standard error {errors:?}"
		);
	}
}
