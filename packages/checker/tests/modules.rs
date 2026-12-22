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
