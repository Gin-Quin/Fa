use std::env;
use std::fs;
use std::path::Path;

use fa_checker::{Target, check};
use fa_conformance::programs;
use fa_parser::parse;

fn validated(path: &Path, target: Target, golden: bool) -> Option<String> {
	let source = fs::read_to_string(path).unwrap();
	let tree = parse(&source);
	let checked = check(&tree, target);
	if golden && let Some(diagnostic) = tree.diagnostics.iter().chain(&checked.diagnostics).next() {
		panic!("{} ({target:?}): {diagnostic:?}", path.display());
	}
	let program = checked.program?;
	let file = path.file_name().unwrap().to_string_lossy();
	let lowered = fa_lowering::lower(&program, &file, &tree.source_map);
	if let Err(errors) = fa_ir::validate(&lowered) {
		panic!("{} ({target:?}): {errors:#?}\n{lowered}", path.display());
	}
	let text = lowered.to_string();
	assert_eq!(
		fa_ir::parse(&text),
		Ok(lowered),
		"{} ({target:?})",
		path.display()
	);
	Some(text)
}

#[test]
fn every_accepted_program_lowers_to_valid_intermediate_representation_on_each_target() {
	for folder in ["../checker/tests/cases", "../../conformance/level-0"] {
		let files = programs(Path::new(folder));
		for target in [Target::JavaScript, Target::Native] {
			let accepted = files
				.iter()
				.filter(|path| validated(path, target, false).is_some())
				.count();
			println!(
				"{folder} ({target:?}): {accepted} accepted out of {}",
				files.len()
			);
			assert!(
				accepted > 0,
				"no accepted programs in {folder} for {target:?}"
			);
		}
	}
}

#[test]
fn each_example_lowers_exactly_as_written() {
	let files = programs(Path::new("tests/programs"));
	assert!(!files.is_empty());
	for path in files {
		compare(&path, Target::JavaScript, "ir");
		if path.with_extension("native.ir").exists() {
			compare(&path, Target::Native, "native.ir");
		}
	}
}

fn compare(path: &Path, target: Target, extension: &str) {
	let actual = validated(path, target, true)
		.unwrap_or_else(|| panic!("{} ({target:?}): missing checked program", path.display()));
	let golden = path.with_extension(extension);
	if env::var("UPDATE_GOLDEN").as_deref() == Ok("1") {
		fs::write(&golden, actual).unwrap();
		return;
	}
	let expected =
		fs::read_to_string(&golden).unwrap_or_else(|error| panic!("{}: {error}", golden.display()));
	if actual != expected {
		let line = actual
			.split_inclusive('\n')
			.zip(expected.split_inclusive('\n'))
			.take_while(|(left, right)| left == right)
			.count()
			+ 1;
		panic!(
			"{} differs at line {line}\nexpected:\n{expected}\nactual:\n{actual}",
			golden.display()
		);
	}
}

#[test]
fn a_template_without_parts_is_the_empty_string() {
	use fa_checker::checked::{ExpressionKind, Statement};

	// The parser makes "" a literal, so no source file gives this template.
	let tree = parse("let text = \"\"");
	let mut program = check(&tree, Target::JavaScript).program.unwrap();
	let lower =
		|program: &fa_checker::Program| fa_lowering::lower(program, "empty.fa", &tree.source_map);
	let literal = lower(&program);
	let [Statement::Declare { value, .. }] = program.entry.block.statements.as_mut_slice() else {
		panic!("expected a declaration");
	};
	value.kind = ExpressionKind::Template(Vec::new());
	let template = lower(&program);
	assert_eq!(fa_ir::validate(&template), Ok(()));
	assert_eq!(template, literal);
}
