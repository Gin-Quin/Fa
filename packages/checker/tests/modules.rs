//! Check package rules with the same folder tables as the command line.
use fa_checker::checked::{ExpressionKind, Statement, Type};
use fa_checker::{Checked, Target, check_modules};
use fa_codebase_parser::{Codebase, FileKind, Layout};

fn package(inputs: &[(&str, &str)], path: &str) -> Checked {
	let mut codebase =
		Codebase::from_paths(Layout::Package, inputs.iter().map(|(name, _)| *name), None);
	let entry = codebase.file_by_path(path).unwrap();
	if path.starts_with("application/") && !path.ends_with(".test.fa") {
		codebase.files[entry].kind = FileKind::Program;
	}
	let inputs: Vec<_> = codebase
		.files
		.iter()
		.map(|file| *inputs.iter().find(|(name, _)| *name == file.path).unwrap())
		.collect();
	let files = fa_parser::parse_files(&inputs);
	assert!(!files.tree.has_errors(), "{:?}", files.tree.diagnostics);
	check_modules(&files, &codebase, entry, Target::JavaScript)
}

fn errors(checked: &Checked) -> Vec<&str> {
	checked
		.diagnostics
		.iter()
		.filter(|d| d.is_error())
		.filter_map(|d| d.code)
		.collect()
}

#[test]
fn application_entries_receive_arguments_and_can_set_status() {
	let path = "application/main.fa";
	let checked = package(
		&[(
			path,
			"export function = (arguments: Array<String>): Integer => arguments.length",
		)],
		path,
	);
	assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
	let entry = checked.program.unwrap().entry;
	let ExpressionKind::Call { arguments, .. } = entry.block.result.unwrap().kind else {
		panic!()
	};
	assert!(matches!(arguments[0].kind, ExpressionKind::Arguments));
}

#[test]
fn invalid_application_signatures_and_statements_get_local_errors() {
	let path = "application/main.fa";
	for source in [
		"export = 2",
		"export function = (n: Integer) => n",
		"export function = (): String => \"hello\"",
		"let only = 1",
	] {
		let checked = package(&[(path, source)], path);
		assert_eq!(
			errors(&checked),
			["MOD015"],
			"{source} {:?}",
			checked.diagnostics
		);
	}
	let checked = package(
		&[(
			path,
			"console.log(1)\nexport function = () => console.log(2)",
		)],
		path,
	);
	assert_eq!(errors(&checked), ["MOD006"]);
}

#[test]
fn configuration_exports_the_checked_value_after_initialization() {
	let path = "package.fa";
	let checked = package(
		&[(
			path,
			"let name = \"tools\"\nexport = { name, version = \"1.0.0\" }",
		)],
		path,
	);
	assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
	let entry = checked.program.unwrap().entry;
	assert_eq!(entry.modules.len(), 2);
	assert!(matches!(
		entry.block.result.unwrap().value_type,
		Type::Object(_)
	));
}

#[test]
fn checking_a_library_does_not_invoke_its_export() {
	let path = "library/label.fa";
	let checked = package(
		&[(path, "export function = (name: String) => \"Hello {name}\"")],
		path,
	);
	assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
	let entry = checked.program.unwrap().entry;
	assert!(entry.block.statements.is_empty() && entry.block.result.is_none());
}

#[test]
fn an_unhandled_entry_error_is_propagated_to_the_runner() {
	let path = "application/main.fa";
	let checked = package(
		&[(
			path,
			"type Failure = Errors { Lost }\nexport function = (): Void throws Failure => throw Failure.Lost",
		)],
		path,
	);
	assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
	let entry = checked.program.unwrap().entry;
	assert_ne!(entry.errors, Type::Never);
	assert!(matches!(
		entry.block.statements.as_slice(),
		[Statement::Expression(_)]
	));
}

#[test]
fn the_application_can_reach_only_public_library_members() {
	let path = "application/main.fa";
	let checked = package(
		&[
			(
				"library/utils/format.fa",
				"export function = (n: Integer) => \"{n}\"",
			),
			(
				"library/numbers.fa",
				"export namespace = { let answer = 42 }",
			),
			(
				path,
				"use { format } = library.utils\nuse Numbers = library.numbers\nexport function = () => console.log(format(Numbers.answer))",
			),
		],
		path,
	);
	assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
	assert_eq!(checked.program.unwrap().entry.modules.len(), 1);
}

#[test]
fn test_groups_can_have_private_helpers_and_both_see_the_same_outer_declaration() {
	let path = "library/suite.test.fa";
	let checked = package(
		&[(
			path,
			r#"
	let value = 2
	namespace one = {
		function helper = () => value + 1
		test "sum" { assert helper() == 3 }
	}
	namespace two = {
		let amount = 5
		function helper = () => value + amount
		test "sum" { assert helper() == 7 }
	}
"#,
		)],
		path,
	);
	assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
	let tests = checked.program.unwrap().tests;
	assert_eq!(
		(&tests[0].name, tests[0].body.modules.len()),
		(&"one.sum".to_string(), 1)
	);
	assert_eq!(
		(&tests[1].name, tests[1].body.modules.len()),
		(&"two.sum".to_string(), 2)
	);
}

#[test]
fn empty_patterns_are_checked_in_their_scope_without_becoming_statements() {
	let path = "application/main.fa";
	let checked = package(
		&[(
			path,
			"let {} = source()\nfunction source = () => ({ n = 1 })\nexport function = () => 0",
		)],
		path,
	);
	assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
	let entry = checked.program.unwrap().entry;
	assert!(entry.modules.is_empty() && entry.block.statements.is_empty());

	let checked = package(
		&[(path, "let {} = missing\nexport function = () => 0")],
		path,
	);
	assert_eq!(errors(&checked), ["E-DECL-1"]);
	assert!(!checked.diagnostics[0].message.contains("default"));
}
