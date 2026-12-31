//! What the compiler reads while it computes values: the configuration, the clock and files.

use std::fs;

use super::{command, fa, finish, folder, outcome};

/// The configuration of a workspace, and the package that uses another one.
const WORKSPACE: [(&str, &str); 6] = [
	(
		"workspace.fa",
		"export = { license = \"MIT\", build = { output = \"out\", minify = false }, develop = { port = 4000 } }\n",
	),
	(
		"packages/tools/package.fa",
		"export = { name = \"tools\", version = \"9.0.0\" }\n",
	),
	(
		"packages/tools/library/about.fa",
		"export function = () => \"{std.package.name} {std.package.version}\"\n",
	),
	(
		"packages/shop/dependencies.fa",
		"export = { tools = \"../tools\" }\n",
	),
	(
		"packages/shop/package.fa",
		r#"export = {
	name = "shop {{x}} \"q\""
	version = @readFile("version.txt")
	targets = ["bun", "native"]
	overrides = { native = { build = { sourceMaps = true } } }
}
"#,
	),
	(
		"packages/shop/application/main.fa",
		r#"use { package, build } = std
use { about } = deps.tools

static label = package.name + "!"
type Size = { count: Integer where self <= std.develop.port }

@if build.target is "native" {
	function place = () => "native"
} @else {
	function place = () => "script"
}

export function = () => {
	let size: Size = { count = 4000 }
	console.log("{label} v{package.version} {package.license} {package.description}")
	console.log(about(), place(), size.count)
	console.log(build.builtAt, build.minify, build.sourceMaps, build.output)
	@for target in package.targets { console.log(target) }
}
"#,
	),
];

#[test]
fn the_configuration_gives_static_values_to_each_package() {
	let directory = folder("static-configuration", &WORKSPACE);
	let package = directory.join("packages/shop");
	fs::write(package.join("version.txt"), "1.2.3").unwrap();
	for (target, place, maps) in [("bun", "script", false), ("native", "native", true)] {
		let target = format!("--target={target}");
		let mut run = command(&package, &["run", &target]);
		let found = finish(run.env("SOURCE_DATE_EPOCH", "1700000000"));
		let expected = format!(
			"shop {{x}} \"q\"! v1.2.3 MIT none\ntools 9.0.0 {place} 4000\n1700000000000 false {maps} out\nbun\nnative\n"
		);
		assert_eq!(found, outcome(0, &expected, ""));
	}
}

#[test]
fn a_build_reads_the_files_of_its_folder() {
	let source = r#"static pages = @readDirectory("pages")
@for page in pages {
	console.log(page.name, page.path, page.isDirectory)
	@if not page.isDirectory { console.log(@readFile(page.path)) }
}
static version = @readFile("version.txt")
static major = @version.split(".").get(0) ?? "none"
console.log(version, major)
"#;
	let files = [
		("main.fa", source),
		("version.txt", "1.4"),
		("pages/index.txt", "Home"),
		("pages/about.txt", "About"),
		("pages/more/deep.txt", "Deep"),
	];
	let directory = folder("static-files", &files);
	let expected = "about.txt pages/about.txt false\nAbout\nindex.txt pages/index.txt false\nHome\nmore pages/more true\n1.4 1\n";
	assert_eq!(
		fa(&directory, &["run", "main.fa"]),
		outcome(0, expected, "")
	);
}

#[test]
fn a_file_that_the_compiler_cannot_read_is_an_error() {
	let source = r#"static missing = @readFile("missing.txt")
static outside = @readFile("../../etc/passwd")
static absolute = @readFile("/etc/passwd")
static folder1 = @readFile("pages")
static file = @readDirectory("main.fa")
static none1 = @readFile()
static number = @readFile(12)
"#;
	let files = [("main.fa", source), ("pages/index.txt", "Home")];
	let directory = folder("static-files-refused", &files);
	let found = fa(&directory, &["check", "main.fa"]);
	let expected = [
		("1:28", "META009", "Cannot read `missing.txt`: "),
		("2:28", "META008", "Cannot read `../../etc/passwd`: "),
		("3:29", "META008", "Cannot read `/etc/passwd`: "),
		("4:28", "META009", "Cannot read `pages`: "),
		("5:30", "META009", "Cannot read `main.fa`: "),
		("6:16", "FN024", "`@readFile` takes one argument"),
		("7:27", "E-TYPE-1", ""),
	];
	assert_eq!(found.status, 1);
	let lines: Vec<_> = found.errors.lines().collect();
	assert_eq!(lines.len(), expected.len(), "{found:?}");
	for (line, (place, code, message)) in lines.iter().zip(expected) {
		let start = format!("main.fa:{place}: error[{code}]: {message}");
		assert!(line.starts_with(&start), "{line}\n{start}");
	}
}

#[test]
fn a_test_can_run_while_compiling() {
	let source = r#"let base = 40
static names = ["a", "b"]
@for name in names {
	@test "item {name}" { assert name.length == base - 39 }
}
@test skip "later" { assert base == 1 }
test "at run time" { console.log(base) }
"#;
	let directory = folder("static-tests", &[("main.test.fa", source)]);
	let run = || fa(&directory, &["test", "main.test.fa"]);
	let found = run();
	assert_eq!(found.status, 0, "{found:?}");
	let failing = r#"let base = 40
@test "compares" { assert base.toString() == "41" }
@test "throws" { try Integer.parse("a") }
@test "prints" { console.log("x") }
test "at run time" { console.log(base) }
"#;
	fs::write(directory.join("main.test.fa"), failing).unwrap();
	let found = run();
	assert_eq!((found.status, found.output.as_str()), (1, ""));
	for expected in [
		"main.test.fa:2:7: error[TEST003]: The test `compares` fails: assertion failed: base.toString() == \"41\"\n  left: \"40\"\n  right: \"41\"",
		"main.test.fa:3:7: error[TEST003]: The test `throws` fails: ParseError",
		"error[META002]: The compiler can't run this: it writes to the console",
	] {
		assert!(
			found.errors.contains(expected),
			"{expected}\n{}",
			found.errors
		);
	}
}

#[test]
fn a_package_is_checked_for_each_of_its_targets() {
	let main = r#"@if std.build.target is "native" {
	function size = (): Integer => "a"
} @else {
	function size = (): Integer => 1
}

export function = () => {
	let large = 9_007_199_254_740_993
	console.log(size(), large, missing)
}
"#;
	let package = r#"export = { name = "sizes", targets = ["bun", "native", "web"] }
"#;
	let files = [("package.fa", package), ("application/main.fa", main)];
	let directory = folder("checked-targets", &files);
	let found = fa(&directory, &["check"]);
	assert_eq!(found, fa(&directory, &["check", "application/main.fa"]));
	assert_eq!(found.status, 1);
	let lines: Vec<_> = found.errors.lines().collect();
	let [large, for_large, missing, size, for_size] = lines[..] else {
		panic!("{found:?}");
	};
	assert!(large.contains("main.fa:8:14: error[E-NUM-19]"), "{large}");
	assert_eq!(for_large, "  only for bun and web");
	assert!(
		missing.contains("main.fa:9:29: error[E-DECL-1]"),
		"{missing}"
	);
	assert!(size.contains("main.fa:2:33: error[E-TYPE-1]"), "{size}");
	assert_eq!(for_size, "  only for native");
}
