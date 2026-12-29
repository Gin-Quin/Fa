//! Exercise path lookup through the CLI to cover discovery as well as checking.

use std::fs;

use super::{SYNTAX_ERROR, fa, folder, outcome};

#[test]
fn adding_a_sibling_never_redirects_a_root_path_and_its_removal_breaks_only_folder_access() {
	let directory = folder(
		"explicit-neighbors",
		&[
			("main.fa", "console.log(folder.tools.read())\n"),
			("count.fa", "export function = (): Integer => 11\n"),
			("tools/read.fa", "export function = () => root.count()\n"),
		],
	);
	let run = || fa(&directory, &["run", "main.fa"]);
	assert_eq!(run(), outcome(0, "11\n", ""));
	let neighbor = directory.join("tools/count.fa");
	fs::write(&neighbor, "export function = (): Integer => 4\n").unwrap();
	assert_eq!(run(), outcome(0, "11\n", ""));
	fs::write(
		directory.join("tools/read.fa"),
		"function count = () => 1\nexport function = () => count() + folder.count() + root.count()\n",
	)
	.unwrap();
	assert_eq!(run(), outcome(0, "16\n", ""));
	fs::remove_file(neighbor).unwrap();
	let missing = run();
	assert_eq!(missing.status, 1, "{missing:?}");
	assert!(
		missing.errors.contains("tools/read.fa:2:")
			&& missing.errors.contains("no member named `count`"),
		"{missing:?}"
	);
}

#[test]
fn a_bare_name_only_suggests_a_path_and_never_loads_its_neighbor() {
	let directory = folder(
		"explicit-suggestions",
		&[
			("main.fa", "console.log(Math.max(4, 5))\n"),
			("Math.fa", SYNTAX_ERROR),
			("console.fa", SYNTAX_ERROR),
			("other.fa", SYNTAX_ERROR),
		],
	);
	assert_eq!(fa(&directory, &["run", "main.fa"]), outcome(0, "5\n", ""));
	for source in [
		"console.log(other())",
		"use run = other",
		"let a: other = 1",
		"function example = (value: other) => value",
		"function example = (value: other<Integer>) => value",
		"function example = (value: Integer = other) => value",
		"function example = (): Integer => { use value = other\nvalue }",
	] {
		fs::write(directory.join("main.fa"), source).unwrap();
		let result = fa(&directory, &["check", "main.fa"]);
		assert_eq!(result.status, 1, "{source} {result:?}");
		assert!(
			result.errors.contains("folder.other"),
			"{source} {result:?}"
		);
		assert!(!result.errors.contains("other.fa:"), "{source} {result:?}");
	}
}

#[test]
fn aliasing_a_folder_preserves_the_original_binding_and_initializes_it_once() {
	let directory = folder(
		"explicit-aliases",
		&[
			(
				"main.fa",
				r#"use local = folder
use { reports { read, total as value } } = local
console.log(read(), value, root.reports.total)
"#,
			),
			(
				"reports/(extra)/read.fa",
				r#"export function = (): Integer => {
	use { total } = folder
	total
}
"#,
			),
			(
				"reports/total.fa",
				"export = do { console.log(\"init\")\n42 }\n",
			),
			("reports/broken.fa", SYNTAX_ERROR),
			("unrelated.fa", SYNTAX_ERROR),
		],
	);
	for args in [
		&["run", "main.fa"][..],
		&["compiler", "interpret", "main.fa"],
	] {
		assert_eq!(fa(&directory, args), outcome(0, "init\n42 42 42\n", ""));
	}
}

#[test]
fn a_dependency_and_a_root_entry_can_share_a_name() {
	let directory = folder(
		"explicit-dependencies",
		&[
			("workspace.fa", "export = {}\n"),
			(
				"packages/shared/package.fa",
				"export = { name = \"shared\" }\n",
			),
			("packages/shared/library/example.fa", "export = 1\n"),
			("packages/tool/package.fa", "export = { name = \"tool\" }\n"),
			("packages/tool/library/example.fa", "export = 3\n"),
			(
				"packages/tool/dependencies.fa",
				"export = { example = \"../shared\", library = \"../shared\" }\n",
			),
			(
				"packages/tool/library/read.fa",
				"use other = deps.example\nexport = root.example + other.example\n",
			),
			(
				"packages/tool/application/library/example.fa",
				"export = 7\n",
			),
			(
				"packages/tool/application/main.fa",
				r#"use { library as shared } = deps
export function = () => {
	console.log(library.read, deps.example.example, shared.example, root.library.example)
}
"#,
			),
		],
	);
	let tool = directory.join("packages/tool");
	assert_eq!(fa(&tool, &["check", "dependencies.fa"]), outcome(0, "", ""));
	assert_eq!(fa(&tool, &["run"]), outcome(0, "4 1 1 7\n", ""));
	fs::write(
		tool.join("application/main.fa"),
		"export function = () => console.log(example.example)\n",
	)
	.unwrap();
	let result = fa(&tool, &["check"]);
	assert_eq!(result.status, 1, "{result:?}");
	assert!(result.errors.contains("deps.example"), "{result:?}");

	fs::write(tool.join("library/read.fa"), "export = library.example\n").unwrap();
	let result = fa(&tool, &["check", "library/read.fa"]);
	assert_eq!(result.status, 1, "{result:?}");
	assert!(result.errors.contains("deps.library"), "{result:?}");
	assert!(!result.errors.contains("use library ="), "{result:?}");
}

#[test]
fn configuration_can_only_see_its_own_helpers_and_the_workspace_helpers() {
	let directory = folder(
		"explicit-config",
		&[
			(
				"workspace.fa",
				"export = { build = { output = folder.common } }\n",
			),
			("common.fa", "export = \"workspace\"\n"),
			(
				"packages/tool/package.fa",
				"export = { name = folder.common, description = workspace.common }\n",
			),
			("packages/tool/common.fa", "export = \"tool\"\n"),
			("packages/tool/library/common.fa", "export = \"library\"\n"),
		],
	);
	let tool = directory.join("packages/tool");
	let check = || fa(&tool, &["check", "package.fa"]);
	assert_eq!(check(), outcome(0, "", ""));
	for name in [
		"common",
		"root.common",
		"library.common",
		"folder.library.common",
		"deps.example.common",
		"folder.package",
	] {
		fs::write(
			tool.join("package.fa"),
			format!("export = {{ name = {name} }}\n"),
		)
		.unwrap();
		let result = check();
		assert_eq!(result.status, 1, "{name} {result:?}");
		assert!(result.errors.contains("E-DECL-1"), "{name} {result:?}");
	}
}

#[test]
fn the_only_file_in_a_directory_can_use_both_namespaces() {
	let directory = folder(
		"explicit-single",
		&[(
			"main.fa",
			"use here = folder\nuse base = root\nexport = 37\nconsole.log(here.main, base.main)\n",
		)],
	);
	assert_eq!(
		fa(&directory, &["run", "main.fa"]),
		outcome(0, "37 37\n", "")
	);
}

#[test]
fn unused_duplicates_in_the_standalone_namespace_are_diagnosed_without_parsing_them() {
	for (key, other, code) in [
		("group", "(helpers)/report.fa", "MOD003"),
		("folder", "report/helper.fa", "MOD003"),
		("case", "(helpers)/Report.fa", "MOD002"),
	] {
		let directory = folder(
			&format!("explicit-collision-{key}"),
			&[
				("main.fa", "console.log(1)\n"),
				("report.fa", SYNTAX_ERROR),
				(other, SYNTAX_ERROR),
			],
		);
		let result = fa(&directory, &["check", "main.fa"]);
		assert_eq!(result.status, 1, "{result:?}");
		assert!(
			result.errors.contains(code) && result.errors.contains("report"),
			"{result:?}"
		);
		assert!(
			result.errors.lines().all(|line| line.contains(code)),
			"{result:?}"
		);
	}
}

#[test]
fn nested_tests_share_their_source_tree_but_do_not_introduce_names() {
	let directory = folder(
		"explicit-test-roots",
		&[
			("package.fa", "export = { name = \"tests\" }\n"),
			("library/count.fa", "export = 2\n"),
			("application/count.fa", "export = 3\n"),
			("application/main.fa", "export function = () => {}\n"),
			("application/tools/count.fa", "export = 5\n"),
			(
				"application/tools/(checks)/values.test.fa",
				r#"test "three counts" {
	assert folder.count + root.count + library.count == 10
}
"#,
			),
		],
	);
	let result = fa(&directory, &["test"]);
	assert!(
		result.status == 0 && result.output.contains("three counts"),
		"{result:?}"
	);
	fs::write(
		directory.join("application/main.fa"),
		"export function = () => console.log(root.tools.values)\n",
	)
	.unwrap();
	let result = fa(&directory, &["check", "application/main.fa"]);
	assert!(
		result.status == 1 && result.errors.contains("no member named `values`"),
		"{result:?}"
	);
}

#[test]
fn visiting_a_namespace_checks_its_table_even_when_the_path_goes_deeper() {
	let directory = folder(
		"explicit-visited-namespace",
		&[
			("main.fa", "console.log(1)\n"),
			("tools/unit.fa", SYNTAX_ERROR),
			("tools/(old)/unit.fa", SYNTAX_ERROR),
			("tools/nested/answer.fa", "export = 42\n"),
		],
	);
	let check = || fa(&directory, &["check", "main.fa"]);
	assert_eq!(check(), outcome(0, "", ""));
	for text in [
		"use helpers = folder.tools",
		"console.log(root.tools.nested.answer)",
	] {
		fs::write(directory.join("main.fa"), text).unwrap();
		let result = check();
		assert_eq!(result.status, 1, "{result:?}");
		assert_eq!(result.errors.matches("error[").count(), 1, "{result:?}");
		assert!(
			result.errors.contains("MOD003") && result.errors.contains("tools/(old)/unit.fa"),
			"{result:?}"
		);
	}
}

#[test]
fn a_package_can_be_a_renderer() {
	let directory = folder(
		"renderer-package",
		&[
			("workspace.fa", "export = {}\n"),
			(
				"packages/pdf/package.fa",
				"export = { name = \"pdf-lines\" }\n",
			),
			(
				"packages/pdf/library/render.fa",
				"use { Element } = std.ui\n\nexport function = (element: Element): Array<String> => @render(element)\n",
			),
			(
				"packages/pdf/library/Text.pdf-lines.fa",
				"use { Text } = std.ui\n\nexport function = (text: Text): Array<String> => [text.value]\n",
			),
			(
				"packages/pdf/library/Column.pdf-lines.fa",
				"use { Column } = std.ui\n\nexport function = (_column: Column, children: Array<Array<String>>): Array<String> => [\n\tfor child in children { ...child }\n]\n",
			),
			("packages/mail/package.fa", "export = { name = \"mail\" }\n"),
			(
				"packages/mail/dependencies.fa",
				"export = { paper = \"../pdf\" }\n",
			),
			(
				"packages/mail/library/Chart.fa",
				"export component = { property points: Array<Integer> }\n",
			),
			(
				"packages/mail/library/Chart.pdf-lines.fa",
				"use { Chart } = folder\n\nexport function = (chart: Chart): Array<String> => [\"chart {chart.points.length}\"]\n",
			),
			(
				"packages/mail/library/Chart.test.fa",
				"use { Chart } = folder\n\ntest \"a chart\" {\n\tlet lines = deps.paper.render(Chart { points = [1] })\n\tassert lines == [\"chart 1\"]\n}\n",
			),
			(
				"packages/mail/application/main.fa",
				"use { Column, Text } = std.ui\nuse { Chart } = library\n\nexport function = () => {\n\tlet page = Column { children = [Text { value = \"a\" }, Chart { points = [1, 2] }] }\n\tconsole.log(deps.paper.render(page))\n}\n",
			),
		],
	);
	let mail = directory.join("packages/mail");
	let printed = "[\"a\", \"chart 2\"]\n";
	assert_eq!(fa(&mail, &["run"]), outcome(0, printed, ""));
	assert_eq!(
		fa(&mail, &["run", "--target=native"]),
		outcome(0, printed, "")
	);
	let tested = fa(&mail, &["test"]);
	assert_eq!(tested.status, 0, "{tested:?}");

	fs::remove_file(mail.join("library/Chart.pdf-lines.fa")).unwrap();
	let result = fa(&mail, &["check"]);
	assert_eq!(result.status, 1, "{result:?}");
	assert!(
		result
			.errors
			.contains("add `Chart.pdf-lines.fa` beside the component"),
		"{result:?}"
	);
}
