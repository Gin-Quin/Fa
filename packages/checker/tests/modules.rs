//! Check package rules with the same folder tables as the command line.
use fa_checker::checked::{ExpressionKind, Statement, Type};
use fa_checker::{Checked, Target, check_modules, named_files};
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
	check_modules(&files, &codebase, entry, Target::Bun)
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

#[test]
fn namespace_names_are_reserved_for_bindings_but_not_for_fields() {
	for name in ["folder", "root", "library", "deps", "std"] {
		let path = format!("library/{name}.fa");
		for (path, code) in [
			(path.as_str(), "export = 3".to_owned()),
			(
				"library/example.fa",
				format!("let {name} = 3\nexport = {name}"),
			),
			(
				"library/example.fa",
				format!("export function = ({name}: Integer) => {name}"),
			),
			(
				"library/example.fa",
				format!("use {name} = folder\nexport = 1"),
			),
			(
				"library/example.fa",
				format!("export function = () => {{ let {name} = 1\n{name} }}"),
			),
			(
				"library/example.fa",
				format!("export function = <{name}: Integer>() => {name}"),
			),
			(
				"library/example.fa",
				format!("let {{ {name} }} = {{ {name} = 3 }}\nexport = {name}"),
			),
		] {
			let checked = package(&[(path, &code)], path);
			assert_eq!(
				errors(&checked),
				["MOD019"],
				"{path} {code} {:?}",
				checked.diagnostics
			);
			assert!(
				checked
					.diagnostics
					.iter()
					.all(|d| d.code != Some("W-DECL-1"))
			);
		}
		let path = "library/example.fa";
		let source = format!("let item = {{ {name} = 1 }}\nexport = item.{name}");
		let checked = package(&[(path, &source)], path);
		assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
	}
}

#[test]
fn a_package_cannot_import_bare_names_from_another_file() {
	let path = "library/reports/summary.fa";
	for (source, suggestion) in [
		("export = total", "folder.total"),
		("export = count", "root.count"),
		("export = folder.count", "no member named"),
		("export = root.total", "no member named"),
	] {
		let checked = package(
			&[
				("library/count.fa", "export = 1"),
				("library/reports/total.fa", "export = 2"),
				(path, source),
			],
			path,
		);
		assert_eq!(
			errors(&checked),
			["E-DECL-1"],
			"{source} {:?}",
			checked.diagnostics
		);
		assert!(
			checked.diagnostics[0].message.contains(suggestion),
			"{source} {:?}",
			checked.diagnostics
		);
	}
}

#[test]
fn checking_a_string_uses_the_same_paths_as_checking_a_standalone_file() {
	let tree = fa_parser::parse(
		"use { total } = root\nuse local = folder\nconsole.log(total, local.total)\n",
	);
	let checked = fa_checker::check_file(&tree, Target::Bun, "scripts/total.fa");
	assert_eq!(
		errors(&checked),
		["E-DECL-1", "E-DECL-1"],
		"{:?}",
		checked.diagnostics
	);
	assert!(
		checked
			.diagnostics
			.iter()
			.all(|d| d.message.contains("no member named `total`"))
	);
	let tree = fa_parser::parse("export = 1\nconsole.log(folder.total, root.total)\n");
	let checked = fa_checker::check_file(&tree, Target::Bun, "scripts/total.fa");
	assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
}

#[test]
fn a_missing_member_in_a_pattern_is_reported_once_at_the_alias() {
	for pattern in ["missing", "missing as value", "missing { value }"] {
		let path = "library/read.fa";
		let value = if pattern == "missing" {
			"missing"
		} else {
			"value"
		};
		let code = format!("use {{ {pattern} }} = folder\nexport = {value}");
		let checked = package(&[(path, &code)], path);
		assert_eq!(
			errors(&checked),
			["E-DECL-1"],
			"{pattern} {:?}",
			checked.diagnostics
		);
		assert!(
			checked.diagnostics[0]
				.message
				.contains("no member named `missing`")
		);
	}
}

#[test]
fn old_type_paths_and_missing_generic_members_identify_the_unresolved_name() {
	let path = "library/check.fa";
	for (ty, message) in [
		("Box<Integer>", "folder.Box"),
		("models.Box<Integer>", "folder.models"),
		("models.nested.Point", "folder.models"),
		(
			"folder.models.Missing<Integer>",
			"no member named `Missing`",
		),
	] {
		let source = format!("export function = (item: {ty}) => item");
		let checked = package(
			&[
				("library/Box.fa", "export type<Item> = { value: Item }"),
				(
					"library/models/Box.fa",
					"export type<Item> = { value: Item }",
				),
				(
					"library/models/nested/Point.fa",
					"export type = { x: Integer }",
				),
				(path, &source),
			],
			path,
		);
		assert_eq!(
			errors(&checked),
			["E-DECL-1"],
			"{ty} {:?}",
			checked.diagnostics
		);
		assert!(
			checked.diagnostics[0].message.contains(message),
			"{ty} {:?}",
			checked.diagnostics
		);
	}
}

#[test]
fn a_block_alias_distinguishes_a_missing_module_path_from_a_local_reference() {
	let path = "library/read.fa";
	for (binding, declaration) in [
		("use result = other", "let other = 1\n"),
		("use { result } = other", "let other = { result = 1 }\n"),
	] {
		for local in ["", declaration] {
			let source =
				format!("export function = (): Integer => {{\n{local}{binding}\nresult\n}}");
			let checked = package(&[("library/other.fa", "export = 3"), (path, &source)], path);
			let expected: &[&str] = if local.is_empty() { &["E-DECL-1"] } else { &[] };
			assert_eq!(
				errors(&checked),
				expected,
				"{source} {:?}",
				checked.diagnostics
			);
			assert_eq!(checked.program.is_some(), !local.is_empty());
			assert_eq!(
				checked
					.diagnostics
					.iter()
					.any(|d| d.message.contains("folder.other")),
				local.is_empty()
			);
		}
	}
}

#[test]
fn an_alias_conflicts_with_a_local_declaration_but_an_explicit_path_does_not() {
	let path = "library/read.fa";
	let check = |code: &str| {
		package(
			&[
				("library/count.fa", "export function = (): Integer => 4"),
				(path, code),
			],
			path,
		)
	};
	let valid = check("function count = () => 1\nexport = count() + folder.count()");
	assert!(valid.diagnostics.is_empty(), "{:?}", valid.diagnostics);
	let conflict = check("function count = () => 1\nuse count = folder.count\nexport = count()");
	assert_eq!(errors(&conflict), ["E-DECL-2"]);
}

#[test]
fn a_change_of_a_private_value_of_another_file_needs_no_word() {
	let path = "application/main.fa";
	let store = "mutable names = [\"Ada\"]\nexport namespace = { function clear = () mutates names => names.clear() }";
	for body in ["{ clear() }", "do { clear() }"] {
		let main = format!("use {{ clear }} = library.store\nexport function = () => {body}");
		let checked = package(&[(path, &main), ("library/store.fa", store)], path);
		assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
	}
}

#[test]
fn the_paths_of_a_file_name_those_to_load_with_it() {
	let main = "use { texts, numbers { count } } = library
use { line } = texts
export function = () => {
	console.log(library.format(count()), texts.last, texts.none.first)
	@if std.build.target is not \"native\" { library.page() } @else { library.window() }
}";
	let paths = [
		"application/main.fa",
		"library/format.fa",
		"library/numbers/count.fa",
		"library/numbers/total.fa",
		"library/page.fa",
		"library/texts/last.fa",
		"library/texts/line.fa",
		"library/window.fa",
	];
	let codebase = Codebase::from_paths(Layout::Package, paths, None);
	let files = fa_parser::parse_files(&[(paths[0], main)]);
	let named = |target| {
		let named = named_files(&files, &codebase, &[0], target).into_iter();
		named.map(|file| paths[file]).collect::<Vec<_>>()
	};
	assert_eq!(
		named(Target::Bun),
		[paths[1], paths[2], paths[4], paths[5], paths[6]]
	);
	assert_eq!(
		named(Target::Native),
		[paths[1], paths[2], paths[5], paths[6], paths[7]]
	);
}
