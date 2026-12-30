//! Runs the `fa` command on small files and compares everything it gives: standard output,
//! standard error, the exit status and the files it writes.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use fa_driver::{Target, compile, javascript};

#[derive(Debug, PartialEq)]
struct Outcome {
	status: i32,
	output: String,
	errors: String,
}

fn outcome(status: i32, output: &str, errors: &str) -> Outcome {
	Outcome {
		status,
		output: output.to_owned(),
		errors: errors.to_owned(),
	}
}

/// A new folder for one test, with its files.
fn folder(test: &str, files: &[(&str, &str)]) -> PathBuf {
	let folder = Path::new(env!("CARGO_TARGET_TMPDIR"))
		.join("cli")
		.join(test);
	let _ = fs::remove_dir_all(&folder);
	for (name, text) in files {
		let path = folder.join(name);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, text).unwrap();
	}
	fs::create_dir_all(&folder).unwrap();
	folder
}

/// The command, run in a folder.
fn command(folder: &Path, arguments: &[&str]) -> Command {
	let mut command = Command::new(env!("CARGO_BIN_EXE_fa"));
	command
		.args(arguments)
		.current_dir(folder)
		.env_remove("FA_TEST_TIMEOUT")
		.env_remove("FORCE_COLOR");
	command
}

fn finish(command: &mut Command) -> Outcome {
	let output = command.output().unwrap();
	Outcome {
		status: output.status.code().unwrap(),
		output: String::from_utf8(output.stdout).unwrap(),
		errors: String::from_utf8(output.stderr).unwrap(),
	}
}

fn fa(folder: &Path, arguments: &[&str]) -> Outcome {
	finish(&mut command(folder, arguments))
}

fn read(path: PathBuf) -> String {
	fs::read_to_string(path).unwrap()
}

fn files(folder: &Path) -> Vec<String> {
	let mut names: Vec<String> = fs::read_dir(folder)
		.unwrap()
		.map(|entry| entry.unwrap().file_name().into_string().unwrap())
		.collect();
	names.sort();
	names
}

const HELLO: &str = "console.log(\"Hello\")\n";
const STOP: &str = "function increment = (value: Integer): Integer => value + 1\nconsole.log(\"before\")\nconsole.log(increment(9_007_199_254_740_991))\n";
const STOP_ERRORS: &str =
	"stop: integer overflow: 9007199254740992 doesn't fit in Integer\n  at examples/main.fa:1:51\n";
const TYPE_ERROR: &str = "let total: Integer = \"text\"\nconsole.log(total)\n";
const TYPE_DIAGNOSTIC: &str =
	"examples/main.fa:1:22: error[E-TYPE-1]: Expected an `Integer` here, but this is a `String`\n";
const SYNTAX_ERROR: &str = "let total: Integer = \"text\"\nlet x = (1 +\n";
const SYNTAX_DIAGNOSTIC: &str =
	"main.fa:3:1: error: Expected an expression after `+`, found the end of the file\n";

// The help and the version

#[test]
fn help_writes_the_commands_on_standard_output() {
	let folder = folder("help", &[]);
	let help = fa(&folder, &["help"]);
	assert_eq!(help.status, 0);
	assert!(help.output.contains("  check <file.fa> "));
	assert!(
		help.output
			.contains("\nFor the developers of the compiler:\n  compiler ir <file.fa> ")
	);
	assert_eq!(help.errors, "");
	assert_eq!(fa(&folder, &["--help"]), help);
}

#[test]
fn the_command_alone_writes_the_help_on_standard_error_and_fails() {
	let folder = folder("alone", &[]);
	let help = fa(&folder, &["help"]).output;
	assert_eq!(fa(&folder, &[]), outcome(1, "", &help));
}

#[test]
fn version_writes_the_version_of_the_crate() {
	let folder = folder("version", &[]);
	assert_eq!(fa(&folder, &["version"]), outcome(0, "fa 0.1.0\n", ""));
}

// The arguments

#[test]
fn an_unknown_command_is_refused() {
	let folder = folder("unknown-command", &[]);
	for (arguments, name) in [
		(&["new", "package"][..], "new"),
		(&["compiler", "lower", "main.fa"], "compiler lower"),
	] {
		assert_eq!(
			fa(&folder, arguments),
			outcome(
				1,
				"",
				&format!("fa: unknown command `{name}`; `fa help` lists the commands\n")
			)
		);
	}
}

#[test]
fn the_compiler_commands_need_a_command() {
	let folder = folder("compiler-alone", &[]);
	assert_eq!(
		fa(&folder, &["compiler"]),
		outcome(
			1,
			"",
			"fa: `fa compiler` needs a command: `ir`, `llvm` or `interpret`\n"
		)
	);
}

#[test]
fn an_option_that_is_not_built_yet_is_unknown() {
	let folder = folder("unknown-option", &[("main.fa", HELLO)]);
	for (arguments, message) in [
		(
			&["check", "--fix", "main.fa"][..],
			"unknown option `--fix` for `fa check`",
		),
		(
			&["check", "main.fa", "--format=json"],
			"unknown option `--format=json` for `fa check`",
		),
		(
			&["check", "main.fa", "--check"],
			"unknown option `--check` for `fa check`",
		),
		(
			&["format", "main.fa", "--output=out"],
			"unknown option `--output=out` for `fa format`",
		),
		(
			&["build", "--target=wasm", "main.fa"],
			"unknown target `wasm`: choose `bun`, `web` or `native`",
		),
		(
			&["build", "main.fa", "--target=bun", "--target=native"],
			"`--target` is given twice",
		),
	] {
		assert_eq!(
			fa(&folder, arguments),
			outcome(1, "", &format!("fa: {message}\n"))
		);
	}
}

#[test]
fn a_command_without_its_file_is_refused() {
	let folder = folder("missing-file", &[]);
	for command in ["check", "run", "build", "format"] {
		assert_eq!(
			fa(&folder, &[command]),
			outcome(1, "", &format!("fa: `fa {command}` needs a file\n"))
		);
	}
	assert_eq!(
		fa(&folder, &["compiler", "interpret"]),
		outcome(1, "", "fa: `fa compiler interpret` needs a file\n")
	);
}

#[test]
fn everything_after_the_file_is_a_program_argument() {
	let folder = folder("program-arguments", &[("main.fa", HELLO)]);
	for command in [
		&["run", "--target=bun", "main.fa", "first"][..],
		&["run", "main.fa", "--", "--unknown"],
		&["compiler", "interpret", "main.fa", "--overflow-checks=off"],
	] {
		assert_eq!(fa(&folder, command), outcome(0, "Hello\n", ""));
	}
}

#[test]
fn help_and_version_take_no_argument() {
	let folder = folder("help-argument", &[]);
	assert_eq!(
		fa(&folder, &["help", "run"]),
		outcome(1, "", "fa: `fa help` takes no argument: `run`\n")
	);
	assert_eq!(
		fa(&folder, &["version", "--short"]),
		outcome(1, "", "fa: `fa version` takes no argument: `--short`\n")
	);
}

#[test]
fn a_file_that_does_not_end_with_fa_is_refused() {
	let folder = folder("not-fa", &[("main.js", HELLO), ("main.fa", HELLO)]);
	assert_eq!(
		fa(&folder, &["run", "main.js"]),
		outcome(
			1,
			"",
			"fa: `main.js` is not a Fa file: its name does not end with `.fa`\n"
		)
	);
	assert_eq!(
		fa(&folder, &["format", "main.fa", "examples"]),
		outcome(
			1,
			"",
			"fa: `examples` is not a Fa file: its name does not end with `.fa`\n"
		)
	);
	assert_eq!(read(folder.join("main.fa")), HELLO);
}

#[test]
fn the_output_option_needs_a_directory() {
	let folder = folder("output-without-directory", &[("main.fa", HELLO)]);
	for option in ["--output", "--output="] {
		assert_eq!(
			fa(&folder, &["build", "main.fa", option]),
			outcome(
				1,
				"",
				"fa: `--output` needs a directory: `--output=<directory>`\n"
			)
		);
	}
	assert_eq!(
		fa(&folder, &["build", "main.fa", "--output=a", "--output=b"]),
		outcome(1, "", "fa: `--output` is given twice\n")
	);
	assert_eq!(files(&folder), ["main.fa"]);
}

#[test]
fn a_file_that_cannot_be_read_is_named_with_the_reason() {
	let folder = folder("unreadable", &[]);
	for arguments in [
		&["check", "missing.fa"][..],
		&["run", "missing.fa"],
		&["compiler", "ir", "missing.fa"],
		&["format", "missing.fa"],
	] {
		assert_eq!(
			fa(&folder, arguments),
			outcome(
				1,
				"",
				"fa: cannot read missing.fa: No such file or directory (os error 2)\n"
			)
		);
	}
}

// fa check

#[test]
fn check_writes_nothing_for_a_right_program() {
	let folder = folder("check-right", &[("main.fa", HELLO)]);
	assert_eq!(fa(&folder, &["check", "main.fa"]), outcome(0, "", ""));
}

#[test]
fn a_file_alone_is_checked_for_the_target_that_the_command_names() {
	let main = "for parallel item in [1, 2] { console.log(item) }\n";
	let folder = folder("check-target", &[("main.fa", main)]);
	let native = fa(&folder, &["check", "--target=native", "main.fa"]);
	assert_eq!(native, outcome(0, "", ""));
	let bun = fa(&folder, &["check", "main.fa"]);
	assert!(bun.status == 1 && bun.errors.contains("CONC010"), "{bun:?}");
}

#[test]
fn check_succeeds_with_a_warning_alone() {
	let folder = folder("check-warning", &[("main.fa", "console.log(1)\n1 + 1\n")]);
	assert_eq!(
		fa(&folder, &["check", "main.fa"]),
		outcome(
			0,
			"",
			"main.fa:2:1: warning[W-DO-1]: This value is computed, then dropped: use it, or remove it\n"
		)
	);
}

#[test]
fn check_names_the_file_as_it_is_typed_and_fails_on_an_error() {
	let folder = folder("check-error", &[("examples/main.fa", TYPE_ERROR)]);
	assert_eq!(
		fa(&folder, &["check", "examples/main.fa"]),
		outcome(1, "", TYPE_DIAGNOSTIC)
	);
}

#[test]
fn a_file_with_a_syntax_error_is_not_checked() {
	let folder = folder("check-syntax", &[("main.fa", SYNTAX_ERROR)]);
	assert_eq!(
		fa(&folder, &["check", "main.fa"]),
		outcome(1, "", SYNTAX_DIAGNOSTIC)
	);
}

// fa run

#[test]
fn run_runs_the_program_with_bun() {
	let folder = folder("run", &[("main.fa", HELLO)]);
	assert_eq!(fa(&folder, &["run", "main.fa"]), outcome(0, "Hello\n", ""));
}

#[test]
fn run_ends_with_status_101_when_the_program_stops() {
	let folder = folder("run-stop", &[("examples/main.fa", STOP)]);
	assert_eq!(
		fa(&folder, &["run", "examples/main.fa"]),
		outcome(101, "before\n", STOP_ERRORS)
	);
}

#[test]
fn run_does_not_run_a_program_with_an_error() {
	let folder = folder("run-error", &[("examples/main.fa", TYPE_ERROR)]);
	assert_eq!(
		fa(&folder, &["run", "examples/main.fa"]),
		outcome(1, "", TYPE_DIAGNOSTIC)
	);
}

#[test]
fn run_leaves_no_temporary_file() {
	let folder = folder(
		"run-temporary",
		&[("main.fa", HELLO), ("temporary/.keep", "")],
	);
	let temporary = folder.join("temporary");
	let run = finish(command(&folder, &["run", "main.fa"]).env("TMPDIR", &temporary));
	assert_eq!(run, outcome(0, "Hello\n", ""));
	assert_eq!(files(&temporary), [".keep"]);
}

#[test]
fn run_without_bun_fails_with_a_message() {
	let folder = folder("run-without-bun", &[("main.fa", HELLO)]);
	let run = finish(
		command(&folder, &["run", "main.fa"])
			.env("PATH", "")
			.env("HOME", &folder),
	);
	assert_eq!(
		run,
		outcome(
			1,
			"",
			"fa: Bun is not found in PATH nor in ~/.bun/bin: `fa run` needs it\n"
		)
	);
}

// fa build

fn module(source: &str) -> String {
	let compilation = compile(source, "main.fa", Target::Bun).unwrap();
	javascript(compilation.program.as_ref().unwrap()).unwrap()
}

#[test]
fn build_writes_the_module_in_build_beside_the_file() {
	let folder = folder("build", &[("examples/main.fa", HELLO)]);
	assert_eq!(
		fa(&folder, &["build", "examples/main.fa"]),
		outcome(0, "", "")
	);
	assert_eq!(files(&folder.join("examples")), ["build", "main.fa"]);
	assert_eq!(files(&folder.join("examples/build")), ["bun"]);
	assert_eq!(files(&folder.join("examples/build/bun")), ["main.js"]);
	let built = read(folder.join("examples/build/bun/main.js"));
	assert_eq!(built.replace("examples/main.fa", "main.fa"), module(HELLO));
}

#[test]
fn build_writes_the_module_in_the_output_directory() {
	let folder = folder("build-output", &[("main.fa", HELLO)]);
	assert_eq!(
		fa(&folder, &["build", "main.fa", "--output=out/web"]),
		outcome(0, "", "")
	);
	assert_eq!(files(&folder), ["main.fa", "out"]);
	assert_eq!(files(&folder.join("out/web/bun")), ["main.js"]);
	assert_eq!(read(folder.join("out/web/bun/main.js")), module(HELLO));
}

const PAGE: &str = "use { Text } = std.ui

export component = {
	render { Text { value = \"hello\" } }
}
";

#[test]
fn the_web_target_gives_a_page_and_its_script() {
	let folder = folder("web", &[("a & b.fa", PAGE)]);
	assert_eq!(fa(&folder, &["check", "a & b.fa"]), outcome(0, "", ""));
	let build = ["build", "--target=web", "a & b.fa"];
	assert_eq!(fa(&folder, &build), outcome(0, "", ""));
	assert_eq!(files(&folder.join("build/web")), ["a & b.html", "a & b.js"]);
	let page = read(folder.join("build/web/a & b.html"));
	assert!(page.contains("<title>a &amp; b</title>"), "{page}");
	assert!(page.contains("src=\"./a &amp; b.js\""), "{page}");
	let run = fa(&folder, &["run", "--target=web", "a & b.fa"]);
	let message = "fa: `fa run` can't open a page: write it with `fa build --target=web`\n";
	assert_eq!(run, outcome(1, "", message));
}

#[test]
fn a_file_alone_is_checked_for_a_page_when_it_starts_with_a_component() {
	let wait = "use { sleep } = std.time\n\nsleep(1)\n";
	let page = format!("use {{ sleep }} = std.time\n{PAGE}\nfunction wait = () => sleep(1)\n");
	let folder = folder("alone", &[("wait.fa", wait), ("page.fa", &page)]);
	assert_eq!(fa(&folder, &["check", "wait.fa"]), outcome(0, "", ""));
	let checked = fa(&folder, &["check", "page.fa"]);
	assert_eq!(checked.status, 1);
	assert!(checked.errors.contains("page.fa:8:"), "{checked:?}");
	assert!(checked.errors.contains("error[CONC020]"), "{checked:?}");
}

#[test]
fn a_package_that_displays_a_component_is_a_page_unless_it_names_its_targets() {
	let configuration = |targets| format!("export = {{ name = \"shop\"{targets} }}\n");
	let files = [
		("package.fa", &*configuration("")),
		("application/main.fa", PAGE),
	];
	let folder = folder("checked-target", &files);
	assert_eq!(fa(&folder, &["check"]), outcome(0, "", ""));
	assert_eq!(
		fa(&folder, &["check", "application/main.fa"]),
		outcome(0, "", "")
	);
	assert_eq!(fa(&folder, &["build", "--target=web"]), outcome(0, "", ""));
	assert_eq!(
		self::files(&folder.join("build/web")),
		["index.html", "index.js"]
	);
	let native = configuration(", targets = [\"wasm\", \"native\"]");
	fs::write(folder.join("package.fa"), native).unwrap();
	for arguments in [&["check"][..], &["check", "application/main.fa"]] {
		let checked = fa(&folder, arguments);
		assert_eq!(checked.status, 1);
		assert!(checked.errors.contains("error[CMP007]"), "{checked:?}");
	}
}

#[test]
fn the_blocks_of_the_entry_file_of_an_application_run_once() {
	for function in ["function", "async function"] {
		let main = format!(
			"state isOpen = true\n\nwatch {{ console.log(\"open {{isOpen}}\") }}\n\n\
			 export {function} = () => {{\n\tconsole.log(\"run\")\n}}\n"
		);
		let configuration = "export = { name = \"shop\" }\n";
		let files = [
			("package.fa", configuration),
			("application/main.fa", &main),
		];
		let folder = folder("entry-blocks", &files);
		assert_eq!(fa(&folder, &["run"]), outcome(0, "open true\nrun\n", ""));
	}
}

#[test]
fn the_native_target_gives_an_executable() {
	let folder = folder(
		"native",
		&[("examples/main.fa", STOP), ("temporary/.keep", "")],
	);
	let stopped = outcome(
		101,
		"before\n9007199254740992\n",
		"stop: integer overflow: 9223372036854775808 doesn't fit in Integer\n  at examples/main.fa:1:51\n",
	);
	let source = format!("{STOP}console.log(increment(9_223_372_036_854_775_807))\n");
	fs::write(folder.join("examples/main.fa"), source).unwrap();
	let temporary = folder.join("temporary");
	let run = finish(
		command(&folder, &["run", "--target=native", "examples/main.fa"])
			.env("TMPDIR", &temporary)
			.env("HOME", &folder),
	);
	assert_eq!(run, stopped);
	assert_eq!(files(&temporary), [".keep"]);

	let build = ["build", "--target=native", "examples/main.fa"];
	let checked = [&build[..], &["--overflow-checks=true"]].concat();
	let wrapped = outcome(0, "before\n9007199254740992\n-9223372036854775808\n", "");
	let executable = folder.join("examples/build/native/main");
	for (build, expected) in [(&build[..], wrapped), (&checked, stopped)] {
		assert_eq!(fa(&folder, build), outcome(0, "", ""));
		assert_eq!(finish(&mut Command::new(&executable)), expected);
	}
	let llvm = fa(&folder, &["compiler", "llvm", "examples/main.fa"]);
	assert!(llvm.output.contains("define i32 @fa_entry()"), "{llvm:?}");
}

#[test]
fn build_writes_nothing_for_a_program_with_an_error() {
	let folder = folder("build-error", &[("examples/main.fa", TYPE_ERROR)]);
	assert_eq!(
		fa(&folder, &["build", "examples/main.fa"]),
		outcome(1, "", TYPE_DIAGNOSTIC)
	);
	assert_eq!(files(&folder.join("examples")), ["main.fa"]);
}

#[test]
fn build_names_a_directory_it_cannot_create_with_the_reason() {
	let folder = folder("build-unwritable", &[("main.fa", HELLO)]);
	assert_eq!(
		fa(&folder, &["build", "main.fa", "--output=main.fa"]),
		outcome(
			1,
			"",
			"fa: cannot create main.fa/bun: Not a directory (os error 20)\n"
		)
	);
}

// fa format

const FORMATTED: &str = "let total = 1 + 2\nconsole.log(total)\n";
const UNFORMATTED: &str = "let total   =  1+2\n\n\n\nconsole.log(  total )\n";

#[test]
fn format_leaves_a_formatted_file_as_it_is() {
	let folder = folder("format-formatted", &[("main.fa", FORMATTED)]);
	assert_eq!(fa(&folder, &["format", "main.fa"]), outcome(0, "", ""));
	assert_eq!(read(folder.join("main.fa")), FORMATTED);
}

#[test]
fn format_rewrites_each_unformatted_file() {
	let folder = folder(
		"format-unformatted",
		&[("first.fa", UNFORMATTED), ("second.fa", UNFORMATTED)],
	);
	assert_eq!(
		fa(&folder, &["format", "first.fa", "second.fa"]),
		outcome(0, "", "")
	);
	let expected = "let total = 1 + 2\n\nconsole.log(total)\n";
	assert_eq!(read(folder.join("first.fa")), expected);
	assert_eq!(read(folder.join("second.fa")), expected);
}

#[test]
fn format_check_names_the_unformatted_files_and_changes_nothing() {
	let folder = folder(
		"format-check",
		&[("formatted.fa", FORMATTED), ("unformatted.fa", UNFORMATTED)],
	);
	assert_eq!(
		fa(
			&folder,
			&["format", "--check", "formatted.fa", "unformatted.fa"]
		),
		outcome(1, "unformatted.fa\n", "")
	);
	assert_eq!(read(folder.join("unformatted.fa")), UNFORMATTED);
	assert_eq!(
		fa(&folder, &["format", "formatted.fa", "--check"]),
		outcome(0, "", "")
	);
}

#[test]
fn format_writes_the_syntax_errors_of_a_file_and_still_formats_the_others() {
	let folder = folder(
		"format-syntax",
		&[("main.fa", SYNTAX_ERROR), ("other.fa", UNFORMATTED)],
	);
	assert_eq!(
		fa(&folder, &["format", "main.fa", "other.fa"]),
		outcome(1, "", SYNTAX_DIAGNOSTIC)
	);
	assert_eq!(read(folder.join("main.fa")), SYNTAX_ERROR);
	assert_eq!(
		read(folder.join("other.fa")),
		"let total = 1 + 2\n\nconsole.log(total)\n"
	);
}

// The commands for the developers of the compiler

#[test]
fn compiler_ir_writes_the_text_form_of_the_program() {
	let folder = folder("ir", &[("main.fa", HELLO)]);
	assert_eq!(
		fa(&folder, &["compiler", "ir", "main.fa"]),
		outcome(
			0,
			"file \"main.fa\"\nentry %entry\n\nfunction %entry(): Void {\n\tcall console.log(\"Hello\")\n}\n",
			""
		)
	);
}

#[test]
fn compiler_ir_writes_nothing_for_a_program_with_an_error() {
	let folder = folder("ir-error", &[("examples/main.fa", TYPE_ERROR)]);
	assert_eq!(
		fa(&folder, &["compiler", "ir", "examples/main.fa"]),
		outcome(1, "", TYPE_DIAGNOSTIC)
	);
}

#[test]
fn compiler_interpret_runs_the_program_on_the_interpreter() {
	let folder = folder(
		"interpret",
		&[("main.fa", HELLO), ("examples/main.fa", STOP)],
	);
	assert_eq!(
		fa(&folder, &["compiler", "interpret", "main.fa"]),
		outcome(0, "Hello\n", "")
	);
	assert_eq!(
		fa(&folder, &["compiler", "interpret", "examples/main.fa"]),
		outcome(101, "before\n", STOP_ERRORS)
	);
}

// fa test

#[test]
fn checking_a_test_file_checks_even_the_skipped_tests_without_running_them() {
	let folder = folder(
		"check-tests",
		&[("bad.test.fa", "test skip \"later\" { assert value }\n")],
	);
	let diagnostic = "bad.test.fa:1:28: error[E-DECL-1]: `value` is not declared: declare it with `let` or `mutable` first\n";
	for action in ["check", "test"] {
		assert_eq!(
			fa(&folder, &[action, "bad.test.fa"]),
			outcome(1, "", diagnostic)
		);
	}
}

#[test]
fn tests_are_checked_but_never_run_or_built_as_applications() {
	let folder = folder(
		"test-build",
		&[("one.test.fa", "test \"one\" { console.log(1) }\n")],
	);
	assert_eq!(fa(&folder, &["check", "one.test.fa"]), outcome(0, "", ""));
	for action in ["run", "build"] {
		assert_eq!(
			fa(&folder, &[action, "one.test.fa"]),
			outcome(
				1,
				"",
				"fa: `one.test.fa` is a test file: use `fa test` or `fa check`\n"
			)
		);
	}
	assert_eq!(files(&folder), ["one.test.fa"]);
	assert_eq!(
		fa(&folder, &["test", "one.fa"]),
		outcome(
			1,
			"",
			"fa: `one.fa` is not a test file: its name must end with `.test.fa`\n"
		)
	);
}

#[test]
fn tests_run_in_order_with_fresh_values_and_qualified_names_on_both_engines() {
	let source = r#"mutable count = 0
function next = (n: Integer) => n + 1
test "increments" {
	count = next(count)
	assert count == 1
}
namespace addition = {
	namespace positive = {
		test "increments" {
			console.log(count)
			assert next(count) == 1
		}
	}
}
test skip "not ready" { console.log("never") }
"#;
	let folder = folder("test-passing", &[("math.test.fa", source)]);
	for arguments in [
		&["test", "math.test.fa"][..],
		&["test", "--target=native", "math.test.fa"],
		&["compiler", "interpret", "math.test.fa"],
	] {
		assert_eq!(
			fa(&folder, arguments),
			outcome(
				0,
				"pass math.test.fa:3:1 increments\n0\npass math.test.fa:9:3 addition.positive.increments\nskip math.test.fa:15:1 not ready\n",
				""
			)
		);
	}
}

#[test]
fn assertion_and_error_failures_leave_the_next_test_runnable_on_every_engine() {
	let source = r#"type Problem = Errors { Missing }
function missing = (): Integer throws Problem => { throw Problem.Missing }
function observe = (n: Integer): Integer => {
	console.log(n)
	n
}
function small = (n: Integer) => {
	assert 0 < observe(n) <= observe(5)
}
test "first link" { small(0) }
test "second link" { small(6) }
test "propagates" { console.log(try missing()) }
test "recovers" {
	let value = missing() catch error => 0
	assert observe(value) == 0
}
"#;
	let folder = folder("test-failing", &[("checks.test.fa", source)]);
	let output = "0\nfail checks.test.fa:10:1 first link\n6\n5\nfail checks.test.fa:11:1 second link\nfail checks.test.fa:12:1 propagates\n0\npass checks.test.fa:13:1 recovers\n";
	let errors = "stop: assertion failed: 0 < observe(n) <= observe(5)\n  left: 0\n  right: 0\n  at checks.test.fa:8:2\nstop: assertion failed: 0 < observe(n) <= observe(5)\n  left: 6\n  right: 5\n  at checks.test.fa:8:2\nerror: Problem.Missing\n";
	for arguments in [
		&["test", "checks.test.fa"][..],
		&["test", "--target=native", "checks.test.fa"],
		&["compiler", "interpret", "checks.test.fa"],
	] {
		assert_eq!(fa(&folder, arguments), outcome(1, output, errors));
	}
}

#[test]
fn a_runtime_stop_interrupts_only_its_file() {
	let source = r#"function next = (value: Integer) => value + 1
test "overflow" { console.log(next(9_007_199_254_740_991)) }
test "later" { console.log("never") }
"#;
	let folder = folder(
		"test-stop",
		&[
			("a.test.fa", source),
			("b.test.fa", "test \"next file\" { }\n"),
			("helper.fa", "syntax errors"),
		],
	);
	assert_eq!(
		fa(&folder, &["test"]),
		outcome(
			1,
			"fail a.test.fa:2:1 overflow\nnot run a.test.fa:3:1 later\npass b.test.fa:1:1 next file\n",
			"stop: integer overflow: 9007199254740992 doesn't fit in Integer\n  at a.test.fa:1:37\n"
		)
	);
}

#[test]
fn only_focuses_the_run_but_is_refused_in_ci_or_on_the_default_branch() {
	let folder = folder(
		"test-only",
		&[(
			"one.test.fa",
			"test \"ordinary\" { }\ntest only \"focus\" { }\n",
		)],
	);
	let run = || {
		let mut process = command(&folder, &["test"]);
		process
			.env_remove("CI")
			.env("GIT_CEILING_DIRECTORIES", folder.parent().unwrap());
		process
	};
	let focused = outcome(
		0,
		"skip one.test.fa:1:1 ordinary\npass one.test.fa:2:1 focus\n",
		"",
	);
	assert_eq!(finish(&mut run()), focused);
	assert_eq!(
		finish(run().env("CI", "")),
		outcome(
			1,
			"",
			"fa: one.test.fa:2:1: remove `only` before running tests in CI\n"
		)
	);
	let git = |arguments: &[&str]| {
		assert!(
			Command::new("git")
				.current_dir(&folder)
				.args(arguments)
				.status()
				.unwrap()
				.success()
		);
	};
	git(&["init", "--quiet", "-b", "trunk"]);
	git(&["config", "init.defaultBranch", "trunk"]);
	assert_eq!(
		finish(&mut run()),
		outcome(
			1,
			"",
			"fa: one.test.fa:2:1: remove `only` before running tests on the default branch\n"
		)
	);
	git(&[
		"symbolic-ref",
		"refs/remotes/origin/HEAD",
		"refs/remotes/origin/stable",
	]);
	assert_eq!(finish(&mut run()), focused);
}

#[test]
fn timeout_marks_the_rest_of_the_file_as_not_run() {
	let folder = folder(
		"test-timeout",
		&[(
			"slow.test.fa",
			"test \"slow\" { loop { } }\ntest \"later\" { }\n",
		)],
	);
	let result = finish(command(&folder, &["test"]).env("FA_TEST_TIMEOUT", "1"));
	assert_eq!(
		result,
		outcome(
			1,
			"fail slow.test.fa:1:1 slow\nnot run slow.test.fa:2:1 later\n",
			"fa: slow.test.fa: file exceeded FA_TEST_TIMEOUT (1 s)\n"
		)
	);
}

#[test]
fn duplicate_names_point_at_both_declarations_and_do_not_run_the_first() {
	let folder = folder(
		"duplicates",
		&[(
			"two.test.fa",
			"test \"same\" { console.log(1) }\ntest skip \"same\" { }\n",
		)],
	);
	assert_eq!(
		fa(&folder, &["test"]),
		outcome(
			1,
			"",
			"two.test.fa:2:11: error[TEST002]: A test named `same` already exists in this namespace\n  two.test.fa:1:6: The first test is here\n"
		)
	);
}

#[test]
fn a_file_with_no_selected_body_does_not_evaluate_its_initializers() {
	let folder = folder(
		"no-test",
		&[(
			"skip.test.fa",
			"function setup = (): Integer => { console.log(1)\n 1 }\nlet value = setup()\ntest skip \"later\" { console.log(value) }\n",
		)],
	);
	let result = finish(
		command(&folder, &["test"])
			.env("PATH", "")
			.env("HOME", &folder),
	);
	assert_eq!(result, outcome(0, "skip skip.test.fa:4:1 later\n", ""));
}

#[test]
fn the_test_runner_cleans_up_its_module_even_when_an_assertion_fails() {
	let folder = folder(
		"test-temporary",
		&[
			(
				"one.test.fa",
				"function ready = () => false\ntest \"Ada's check\" { assert ready() }\n",
			),
			("temporary/.keep", ""),
		],
	);
	let temporary = folder.join("temporary");
	let result = finish(command(&folder, &["test"]).env("TMPDIR", &temporary));
	assert_eq!(
		result,
		outcome(
			1,
			"fail one.test.fa:2:1 Ada's check\n",
			"stop: assertion failed: ready()\n  value: false\n  at one.test.fa:2:22\n"
		)
	);
	assert_eq!(files(&temporary), [".keep"]);
}

#[test]
fn build_uses_release_arithmetic_and_every_command_can_override_its_default() {
	let file = "examples/main.fa";
	let folder = folder("overflow-policy", &[(file, STOP)]);
	let build = || {
		finish(
			Command::new(fa_driver::bun().unwrap())
				.current_dir(&folder)
				.arg("examples/build/bun/main.js"),
		)
	};
	let rounded = outcome(0, "before\n9007199254740992\n", "");
	assert_eq!(fa(&folder, &["build", file]), outcome(0, "", ""));
	assert_eq!(build(), rounded);
	for arguments in [
		&["run", "--overflow-checks=false", file][..],
		&["compiler", "interpret", "--overflow-checks=false", file],
	] {
		assert_eq!(fa(&folder, arguments), rounded);
	}
	assert_eq!(
		fa(&folder, &["build", "--overflow-checks=true", file]),
		outcome(0, "", "")
	);
	assert_eq!(build(), outcome(101, "before\n", STOP_ERRORS));
	let ir = fa(
		&folder,
		&["compiler", "ir", file, "--overflow-checks=false"],
	);
	assert!(ir.output.contains(" or round"), "{ir:?}");
}

#[test]
fn tests_can_exercise_release_arithmetic() {
	let source = r#"function next = (n: Int8): Int8 => n + 1
test "wrap" { assert next(127) == -128 }
"#;
	let folder = folder("test-wrap", &[("math.test.fa", source)]);
	assert_eq!(fa(&folder, &["test"]).status, 1);
	for arguments in [
		&["test", "--overflow-checks=false"][..],
		&[
			"compiler",
			"interpret",
			"math.test.fa",
			"--overflow-checks=false",
		],
	] {
		assert_eq!(
			fa(&folder, arguments),
			outcome(0, "pass math.test.fa:2:1 wrap\n", "")
		);
	}
}

#[test]
fn overflow_checks_takes_one_explicit_boolean() {
	let folder = folder("overflow-option", &[("main.fa", HELLO)]);
	for option in [
		"--overflow-checks",
		"--overflow-checks=",
		"--overflow-checks=off",
	] {
		assert_eq!(
			fa(&folder, &["run", option, "main.fa"]),
			outcome(
				1,
				"",
				"fa: expected `--overflow-checks=true` or `--overflow-checks=false`\n"
			)
		);
	}
	assert_eq!(
		fa(
			&folder,
			&[
				"build",
				"main.fa",
				"--overflow-checks=true",
				"--overflow-checks=false"
			]
		),
		outcome(1, "", "fa: `--overflow-checks` is given twice\n")
	);
}

#[test]
fn a_predicate_proves_a_contract_across_files() {
	let directory = folder(
		"predicate",
		&[
			(
				"isPosition.fa",
				include_str!("../../../conformance/modules/level-2/predicate/isPosition.fa"),
			),
			(
				"sampleAt.fa",
				include_str!("../../../conformance/modules/level-2/predicate/sampleAt.fa"),
			),
			(
				"main.fa",
				include_str!("../../../conformance/modules/level-2/predicate/main.fa"),
			),
		],
	);
	for arguments in [
		&["run", "main.fa"][..],
		&["compiler", "interpret", "main.fa"],
	] {
		assert_eq!(fa(&directory, arguments), outcome(0, "8 none none\n", ""));
	}
}

#[test]
fn a_runtime_stop_names_the_file_that_contains_the_operation() {
	let directory = folder(
		"module-stop",
		&[
			(
				"increment.fa",
				"-- another file\nexport function = (n: Integer): Integer => n + 1\n",
			),
			(
				"main.fa",
				"console.log(folder.increment(Integer.maxValue))\n",
			),
		],
	);
	for arguments in [
		&["run", "main.fa"][..],
		&["compiler", "interpret", "main.fa"],
	] {
		let result = fa(&directory, arguments);
		assert_eq!(result.status, 101);
		assert!(
			result.errors.ends_with("  at increment.fa:2:44\n"),
			"{result:?}"
		);
	}
}

#[test]
fn standalone_names_respect_functions_parameters_and_local_values() {
	let directory = folder(
		"standalone-local-names",
		&[
			(
				"main.fa",
				r#"function explicit = (...values: Integer): Integer => values.sum()
let callbacks = [explicit(1, 2)]
function read = (values: Array<Integer>) => values.length
console.log(callbacks, read(callbacks), folder.tools.message)
"#,
			),
			("callbacks.fa", "let broken =\n"),
			("explicit.fa", "console.log(99)\n"),
			("read.fa", "console.log(false)\n"),
			("values.fa", "console.log(1)\n"),
			("tools/message.fa", "export = root.hello\n"),
			("tools/other.fa", "let invalid =\n"),
			("(greetings)/hello.fa", "export = \"Hello\"\n"),
		],
	);
	for args in [
		&["run", "main.fa"][..],
		&["compiler", "interpret", "main.fa"],
	] {
		assert_eq!(fa(&directory, args), outcome(0, "[3] 1 Hello\n", ""));
	}
}

#[test]
fn a_script_can_use_local_names_shared_with_other_scripts() {
	let directory = folder(
		"script-local-names",
		&[
			("package.fa", "export = { name = \"tool\" }\n"),
			(
				"scripts/main.fa",
				"function display = (label: String) => console.log(label, folder.tools.id)\ndisplay(\"item\")\n",
			),
			("scripts/display.fa", "console.log(\"own entry\")\n"),
			("scripts/label.fa", "console.log(2)\n"),
			("scripts/tools/id.fa", "export = root.answer\n"),
			("scripts/tools/other.fa", "console.log(true)\n"),
			("scripts/answer.fa", "export = 42\n"),
		],
	);
	assert_eq!(
		fa(&directory, &["run", "scripts/main.fa"]),
		outcome(0, "item 42\n", "")
	);
	assert_eq!(fa(&directory, &["check"]), outcome(0, "", ""));
}

#[test]
fn a_forward_alias_does_not_load_neighbors_of_the_same_name() {
	let directory = folder(
		"alias-neighbors",
		&[
			(
				"main.fa",
				r#"use display = show
use { show, Row } = folder.tools
use label = folder.tools.label
let row: Row = { value = label }
console.log(display(row), folder.other)
"#,
			),
			(
				"tools/show.fa",
				"export function = (row: folder.Row) => row.value\n",
			),
			("tools/Row.fa", "export type = { value: String }\n"),
			("tools/label.fa", "export = \"ready\"\n"),
			("show.fa", "let broken =\n"),
			("Row.fa", "let broken =\n"),
			("label.fa", "let broken =\n"),
			("other.fa", "export = 3\n"),
		],
	);
	assert_eq!(
		fa(&directory, &["run", "main.fa"]),
		outcome(0, "ready 3\n", "")
	);
}

#[test]
fn standalone_names_include_groups_and_ignore_unrelated_files() {
	let folder = folder(
		"standalone-groups",
		&[
			(
				"main.fa",
				"console.log(folder.greet(), \"unused\") -- broken\n",
			),
			(
				"(helpers)/(nested)/greet.fa",
				"export function = (): String => folder.message\n",
			),
			("(helpers)/message.fa", "export = \"Hello\"\n"),
			("unused.fa", "not valid\n"),
			("broken.fa", "invalid\n"),
			("greet.test.fa", "invalid\n"),
			("log.fa", "invalid\n"),
		],
	);
	assert_eq!(
		fa(&folder, &["run", "main.fa"]),
		outcome(0, "Hello unused\n", "")
	);
}

#[test]
fn the_export_receives_the_top_level_arguments_and_returns_the_status() {
	let folder = folder(
		"argument-values",
		&[(
			"main.fa",
			r#"console.log(arguments)
export function = (arguments: Array<String>): Integer => {
	console.log(arguments.length)
	23
}
"#,
		)],
	);
	for command in [
		&["run", "main.fa", "--", "--flag", "a b", ""][..],
		&[
			"run",
			"--target=native",
			"main.fa",
			"--",
			"--flag",
			"a b",
			"",
		],
		&["compiler", "interpret", "main.fa", "--flag", "a b", ""],
	] {
		assert_eq!(
			fa(&folder, command),
			outcome(23, "[\"--flag\", \"a b\", \"\"]\n3\n", "")
		);
	}
}

#[test]
#[cfg(unix)]
fn invalid_program_arguments_are_decoded_lossily() {
	use std::ffi::OsStr;
	use std::os::unix::ffi::OsStrExt;
	let folder = folder(
		"lossy-arguments",
		&[("main.fa", "console.log(arguments.get(0))\n")],
	);
	for args in [
		&["run", "main.fa"][..],
		&["run", "--target=native", "main.fa"],
		&["compiler", "interpret", "main.fa"],
	] {
		let mut process = command(&folder, args);
		process.arg(OsStr::from_bytes(b"x\xe2\x82y\xff"));
		assert_eq!(finish(&mut process), outcome(0, "x�y�\n", ""));
	}
}

#[test]
fn each_test_reinitializes_neighbouring_values_after_failure() {
	let folder = folder(
		"fresh-test-module",
		&[
			(
				"sample.fa",
				"function init = (): Integer => { console.log(\"init\")\n5 }\nexport = init()\n",
			),
			(
				"a.test.fa",
				"test \"first\" { assert folder.sample == 2 }\ntest \"second\" { assert folder.sample == 5 }\n",
			),
		],
	);
	for args in [
		&["test", "a.test.fa"][..],
		&["compiler", "interpret", "a.test.fa"],
	] {
		let run = fa(&folder, args);
		assert_eq!(run.status, 1, "{run:?}");
		assert_eq!(
			run.output, "init\nfail a.test.fa:1:1 first\ninit\npass a.test.fa:2:1 second\n",
			"{run:?}"
		);
		assert!(run.errors.contains("assertion failed"), "{run:?}");
	}
}

#[test]
fn package_entries_and_scripts_run_in_their_own_roots() {
	let root = folder(
		"package-application",
		&[
			(
				"package.fa",
				"export = { name = \"tool\", entry = \"application/start.fa\", build = { output = \"dist\" } }\n",
			),
			(
				"application/start.fa",
				"export function = (arguments: Array<String>): Integer => { console.log(library.greet(arguments.get(0) ?? \"Guest\"))\n4 }\n",
			),
			(
				"library/greet.fa",
				"export function = (name: String): String => \"Hi {name}\"\n",
			),
			(
				"scripts/seed.fa",
				"console.log(library.greet(arguments.get(0) ?? \"Guest\"))\n",
			),
			(
				"library/greet.test.fa",
				"test \"greeting\" { assert folder.greet(\"Bo\") == \"Hi Bo\" }\n",
			),
		],
	);
	assert_eq!(fa(&root.join("library"), &["check"]), outcome(0, "", ""));
	for args in [
		&["run", "tool", "Amy"][..],
		&["compiler", "interpret", "application/start.fa", "Amy"],
	] {
		assert_eq!(fa(&root, args), outcome(4, "Hi Amy\n", ""));
	}
	assert_eq!(
		fa(&root, &["run", "scripts/seed.fa", "Cy"]),
		outcome(0, "Hi Cy\n", "")
	);
	assert_eq!(fa(&root, &["build"]), outcome(0, "", ""));
	let mut process = Command::new(fa_driver::bun().unwrap());
	process.arg(root.join("dist/bun/main.js")).arg("Dee");
	assert_eq!(finish(&mut process), outcome(4, "Hi Dee\n", ""));
}

#[test]
fn workspace_commands_select_packages_and_tests_by_configuration() {
	let root = folder(
		"workspace-commands",
		&[
			(
				"workspace.fa",
				"export = { build = { output = \"out\" }, test = { include = [\"library/**/*.test.fa\"] } }\n",
			),
			(
				"packages/tools/demo/package.fa",
				"export = { name = \"demo\" }\n",
			),
			(
				"packages/tools/demo/application/main.fa",
				"export function = () => { console.log(\"demo\") }\n",
			),
			(
				"packages/tools/demo/application/ignored.test.fa",
				"test \"ignored\" { assert false }\n",
			),
			(
				"packages/tools/demo/library/nested/double.fa",
				"export function = (n: Integer): Integer => n * 2\n",
			),
			(
				"packages/tools/demo/library/nested/double.test.fa",
				"test \"works\" { assert folder.double(2) == 4 }\n",
			),
			(
				"packages/shared/package.fa",
				"export = { name = \"core\" }\n",
			),
			(
				"packages/shared/library/helpers.test.fa",
				"test \"other\" {}\n",
			),
		],
	);
	let all = fa(&root, &["test"]);
	assert_eq!(all.status, 0, "{all:?}");
	assert!(
		all.output.contains(" works\n")
			&& all.output.contains("other")
			&& !all.output.contains("ignored"),
		"{all:?}"
	);
	let focused = fa(&root, &["test", "core"]);
	assert_eq!(focused.status, 0, "{focused:?}");
	assert!(focused.output.contains("other") && !focused.output.contains(" works\n"));
	let missing = fa(&root, &["check", "missing"]);
	assert!(missing.errors.contains("CLI004"), "{missing:?}");
	let build = fa(&root, &["build"]);
	assert_eq!(build.status, 0, "{build:?}");
	assert!(root.join("packages/tools/demo/out/bun/main.js").is_file());
	assert!(!root.join("packages/shared/out").exists());
	let demo = fa(&root, &["run", "demo"]);
	assert_eq!(demo, outcome(0, "demo\n", ""));
}

#[test]
fn package_check_includes_tests_but_build_excludes_them() {
	let root = folder(
		"package-check",
		&[
			("package.fa", "export = { name = \"tool\" }\n"),
			("application/main.fa", "export function = () => {}\n"),
			(
				"application/bad.test.fa",
				"test \"bad\" { let n: String = 3 }\n",
			),
		],
	);
	let check = fa(&root, &["check"]);
	assert_eq!(check.status, 1, "{check:?}");
	assert!(
		check.errors.contains("application/bad.test.fa") && check.errors.contains("E-TYPE-1"),
		"{check:?}"
	);
	assert_eq!(fa(&root, &["build"]), outcome(0, "", ""));
	let target = fa(&root, &["check", "--target=bun"]);
	assert!(target.errors.contains("remove `--target`"), "{target:?}");
}

#[test]
fn package_test_helpers_see_neighbouring_values_from_their_namespace() {
	let root = folder(
		"package-namespace-tests",
		&[
			("package.fa", "export = { name = \"tool\" }\n"),
			(
				"library/nested/(shared)/start.fa",
				"function begin = (): Integer => { console.log(\"init\")\n3 }\nexport = begin()\n",
			),
			(
				"library/nested/suite.test.fa",
				r#"namespace numbers = {
	function add = (n: Integer) => folder.start + n
	test "first" { assert add(2) == 4 }
	test "second" { assert add(2) == 5 }
}
"#,
			),
		],
	);
	for args in [
		&["test"][..],
		&["compiler", "interpret", "library/nested/suite.test.fa"],
	] {
		let result = fa(&root, args);
		assert_eq!(result.status, 1, "{result:?}");
		assert_eq!(
			result.output,
			"init\nfail library/nested/suite.test.fa:3:2 numbers.first\ninit\npass library/nested/suite.test.fa:4:2 numbers.second\n",
			"{result:?}"
		);
	}
}

#[test]
fn a_nested_script_sees_siblings_and_the_scripts_root() {
	let root = folder(
		"script-siblings",
		&[
			("package.fa", "export = { name = \"tool\" }\n"),
			(
				"scripts/nested/hello.fa",
				"console.log(folder.message, root.punctuation)\n",
			),
			("scripts/nested/message.fa", "export = \"Hello\"\n"),
			("scripts/punctuation.fa", "export = \"!\"\n"),
			("scripts/ignored.fa", "console.log(\"other\")\n"),
		],
	);
	assert_eq!(
		fa(&root, &["run", "scripts/nested/hello.fa"]),
		outcome(0, "Hello !\n", "")
	);
}

#[test]
fn checking_a_configuration_path_evaluates_its_fields_and_its_helpers() {
	let root = folder(
		"check-configuration-path",
		&[
			("workspace.fa", "export = { targets = [\"bun\"] }\n"),
			("shared.fa", "export = \"shared\"\n"),
			(
				"packages/tool/package.fa",
				"export = { name = workspace.shared, test = { timeout = 0 } }\n",
			),
			("packages/tool/application/main.fa", TYPE_ERROR),
		],
	);
	let file = "packages/tool/package.fa";
	let bad = fa(&root, &["check", file]);
	assert_eq!(bad.status, 1, "{bad:?}");
	assert!(
		bad.errors.contains("E-TYPE-1") && bad.errors.contains("timeout"),
		"{bad:?}"
	);
	fs::write(root.join(file), "export = { name = workspace.shared }\n").unwrap();
	assert_eq!(fa(&root, &["check", file]), outcome(0, "", ""));
	fs::write(root.join(file), "export = { targets = [\"bun\"] }\n").unwrap();
	let missing = fa(&root.join("packages/tool"), &["check", "package.fa"]);
	assert!(missing.errors.contains("STR001"), "{missing:?}");
}

#[test]
fn even_an_empty_workspace_checks_its_configuration() {
	let root = folder(
		"empty-workspace",
		&[("workspace.fa", "export = { targets = [\"no\"] }\n")],
	);
	fs::create_dir(root.join("packages")).unwrap();
	for command in [
		&["check"][..],
		&["check", "workspace.fa"],
		&["test"],
		&["build"],
	] {
		let bad = fa(&root, command);
		assert_eq!(bad.status, 1, "{bad:?}");
		assert!(
			bad.errors.contains("workspace.fa") && bad.errors.contains("E-TYPE-1"),
			"{bad:?}"
		);
	}
	fs::write(
		root.join("workspace.fa"),
		"export = { targets = [\"bun\"] }\n",
	)
	.unwrap();
	for command in [
		&["check"][..],
		&["check", "workspace.fa"],
		&["test"],
		&["build"],
	] {
		assert_eq!(fa(&root, command), outcome(0, "", ""));
	}
}

#[test]
fn workspace_outputs_stay_distinct_even_with_an_override() {
	let root = folder(
		"workspace-outputs",
		&[
			("workspace.fa", "export = { targets = [\"bun\"] }\n"),
			("packages/one/package.fa", "export = { name = \"alpha\" }\n"),
			(
				"packages/one/application/main.fa",
				"export function = () => { console.log(\"alpha\") }\n",
			),
			(
				"packages/group/two/package.fa",
				"export = { name = \"beta\" }\n",
			),
			(
				"packages/group/two/application/main.fa",
				"export function = () => { console.log(\"beta\") }\n",
			),
		],
	);
	assert_eq!(fa(&root, &["build", "--output=out"]), outcome(0, "", ""));
	for (member, name) in [("one", "alpha"), ("group/two", "beta")] {
		let path = root.join("packages").join(member).join("out/bun/main.js");
		let mut process = Command::new(fa_driver::bun().unwrap());
		process.arg(path);
		assert_eq!(finish(&mut process), outcome(0, &format!("{name}\n"), ""));
	}
	assert!(!root.join("out").exists());
	let override_arg = format!("--output={}", root.join("shared").display());
	let collision = fa(&root, &["build", &override_arg]);
	assert_eq!(collision.status, 1, "{collision:?}");
	assert!(
		collision.errors.contains("alpha") && collision.errors.contains("beta"),
		"{collision:?}"
	);
	assert!(!root.join("shared/bun/main.js").exists());
	assert_eq!(
		fa(&root, &["build", "alpha", &override_arg]),
		outcome(0, "", "")
	);
	assert!(root.join("shared/bun/main.js").is_file());
}

#[test]
fn build_checks_a_selected_library_but_a_workspace_build_selects_applications() {
	let root = folder(
		"build-library",
		&[
			("workspace.fa", "export = { targets = [\"bun\"] }\n"),
			("packages/tool/package.fa", "export = { name = \"tool\" }\n"),
			(
				"packages/tool/application/main.fa",
				"export function = () => {}\n",
			),
			(
				"packages/shared/package.fa",
				"export = { name = \"shared\" }\n",
			),
			("packages/shared/library/example.fa", "export = 3\n"),
			(
				"packages/shared/library/nested/bad.fa",
				"export function = (): String => 1\n",
			),
			("packages/shared/library/suite.test.fa", SYNTAX_ERROR),
			("packages/shared/scripts/demo.fa", TYPE_ERROR),
		],
	);
	let package = root.join("packages/shared");
	assert_eq!(fa(&root, &["build"]), outcome(0, "", ""));
	assert!(root.join("packages/tool/build/bun/main.js").is_file());
	for checked in [
		fa(&root, &["build", "shared"]),
		fa(&package.join("library"), &["build"]),
	] {
		assert_eq!(checked.status, 1, "{checked:?}");
		assert!(
			checked.errors.contains("library/nested/bad.fa") && checked.errors.contains("E-TYPE-1"),
			"{checked:?}"
		);
	}
	fs::write(package.join("library/nested/bad.fa"), "export = 4\n").unwrap();
	assert_eq!(fa(&package, &["build"]), outcome(0, "", ""));
	assert!(!package.join("build").exists());
}

#[test]
fn format_uses_the_closest_project_even_when_configuration_is_invalid() {
	let root = folder(
		"format-projects",
		&[
			("workspace.fa", "export = { bad = true }\n"),
			("packages/tools/demo/package.fa", "export = 3\n"),
			("packages/tools/demo/library/example.fa", "export = 1+2\n"),
			("packages/tools/demo/library/one.test.fa", UNFORMATTED),
			("packages/tools/demo/scripts/demo.fa", UNFORMATTED),
			("packages/tools/demo/setting.fa", "export = 1+2\n"),
			("packages/shared/package.fa", "export = 2\n"),
			("packages/shared/application/main.fa", UNFORMATTED),
			("packages/other.fa", UNFORMATTED),
			("packages/tools/demo/notes/ignore.fa", UNFORMATTED),
			("packages/tools/demo/dependencies/example.fa", UNFORMATTED),
			("packages/vendor/test/package.fa", UNFORMATTED),
			("other/skip.fa", UNFORMATTED),
		],
	);
	let demo = root.join("packages/tools/demo");
	assert_eq!(fa(&demo.join("library"), &["format"]), outcome(0, "", ""));
	assert_eq!(read(demo.join("library/example.fa")), "export = 1 + 2\n");
	assert_eq!(read(demo.join("setting.fa")), "export = 1 + 2\n");
	let remaining = "packages/shared/application/main.fa";
	assert_eq!(
		fa(&root, &["format", "--check"]),
		outcome(1, &format!("{remaining}\n"), "")
	);
	assert_eq!(
		fa(&root, &["format", "packages", "--check"]),
		outcome(1, &format!("{remaining}\n"), "")
	);
	assert_eq!(read(root.join(remaining)), UNFORMATTED);
	assert_eq!(fa(&root.join("packages"), &["format"]), outcome(0, "", ""));
	assert_eq!(fa(&root, &["format", ".", "--check"]), outcome(0, "", ""));
	assert_ne!(read(root.join(remaining)), UNFORMATTED);
	for path in [
		"packages/other.fa",
		"packages/tools/demo/notes/ignore.fa",
		"packages/tools/demo/dependencies/example.fa",
		"packages/vendor/test/package.fa",
		"other/skip.fa",
	] {
		assert_eq!(read(root.join(path)), UNFORMATTED, "{path}");
	}
}

#[test]
fn format_scans_folders_once_without_crossing_project_or_dependency_boundaries() {
	let root = folder(
		"format-folders",
		&[
			("src/one.fa", UNFORMATTED),
			("src/sub/two.fa", UNFORMATTED),
			("src/nested/package.fa", UNFORMATTED),
			("src/.hidden/skip.fa", UNFORMATTED),
			("src/build/skip.fa", UNFORMATTED),
			("src/node_modules/skip.fa", UNFORMATTED),
			("src/target/skip.fa", UNFORMATTED),
			("src/vendor/skip.fa", UNFORMATTED),
			("src/dependencies/skip.fa", UNFORMATTED),
			("src/other.txt", UNFORMATTED),
			("outside/skip.fa", UNFORMATTED),
		],
	);
	#[cfg(unix)]
	{
		std::os::unix::fs::symlink("../outside/skip.fa", root.join("src/link.fa")).unwrap();
		std::os::unix::fs::symlink("../outside", root.join("src/linked")).unwrap();
		for link in ["src/link.fa", "src/linked", "src/linked/skip.fa"] {
			let result = fa(&root, &["format", link]);
			assert_eq!(result.status, 1, "{result:?}");
			assert!(result.errors.contains("symbolic link"), "{result:?}");
		}
	}
	assert_eq!(
		fa(
			&root,
			&["format", "src", "./src/sub", "src/one.fa", "--check"]
		),
		outcome(1, "src/one.fa\nsrc/sub/two.fa\n", "")
	);
	assert_eq!(fa(&root, &["format", "src"]), outcome(0, "", ""));
	assert_eq!(fa(&root, &["format", "src", "--check"]), outcome(0, "", ""));
	for path in [
		"src/nested/package.fa",
		"src/.hidden/skip.fa",
		"src/build/skip.fa",
		"src/node_modules/skip.fa",
		"src/target/skip.fa",
		"src/vendor/skip.fa",
		"src/dependencies/skip.fa",
		"src/other.txt",
		"outside/skip.fa",
	] {
		assert_eq!(read(root.join(path)), UNFORMATTED, "{path}");
	}
}

#[test]
fn workspace_dependencies_expose_only_the_library_of_each_declared_member() {
	let root = folder(
		"workspace-libraries",
		&[
			("workspace.fa", "export = { targets = [\"bun\"] }\n"),
			(
				"packages/tools/api/package.fa",
				"export = { name = \"api\" }\n",
			),
			(
				"packages/tools/api/relative.fa",
				"export = \"../../domain\"\n",
			),
			(
				"packages/tools/api/dependencies.fa",
				"export = { shared = folder.relative }\n",
			),
			(
				"packages/tools/api/library/(logic)/welcome.fa",
				"export function = (name: String): String => { let user: deps.shared.models.User = { name }\ndeps.shared.text.greet(user) }\n",
			),
			(
				"packages/tools/api/application/main.fa",
				"export function = (arguments: Array<String>): Integer => { console.log(library.welcome(arguments.get(0) ?? \"Ada\"))\n7 }\n",
			),
			(
				"packages/tools/api/scripts/show.fa",
				"console.log(deps.shared.text.greet({ name = \"Bea\" }))\n",
			),
			(
				"packages/tools/api/application/main.test.fa",
				"test \"works\" { assert library.welcome(\"Ada\") == deps.shared.text.greet({ name = \"Ada\" }) }\n",
			),
			(
				"packages/domain/package.fa",
				"export = { name = \"domain\" }\n",
			),
			(
				"packages/domain/dependencies.fa",
				"export = { tools = \"../utils\" }\n",
			),
			(
				"packages/domain/library/(schemas)/models.fa",
				"export namespace = { type User = { name: String } }\n",
			),
			(
				"packages/domain/library/text/greet.fa",
				"export function = (user: root.models.User): String => deps.tools.hello(user.name)\n",
			),
			("packages/domain/library/broken.test.fa", SYNTAX_ERROR),
			("packages/domain/application/main.fa", TYPE_ERROR),
			("packages/domain/scripts/seed.fa", SYNTAX_ERROR),
			(
				"packages/utils/package.fa",
				"export = { name = \"utils\" }\n",
			),
			(
				"packages/utils/library/hello.fa",
				"export function = (name: String): String => \"Hello {name}\"\n",
			),
		],
	);
	let api = root.join("packages/tools/api");
	assert_eq!(fa(&root, &["check", "api"]), outcome(0, "", ""));
	assert_eq!(fa(&api, &["check", "dependencies.fa"]), outcome(0, "", ""));
	assert_eq!(
		fa(&api, &["run", "scripts/show.fa"]),
		outcome(0, "Hello Bea\n", "")
	);
	assert_eq!(
		fa(&root, &["run", "api", "--", "--name"]),
		outcome(7, "Hello --name\n", "")
	);
	assert_eq!(
		fa(&api, &["compiler", "interpret", "application/main.fa"]),
		outcome(7, "Hello Ada\n", "")
	);
	let tests = fa(&root, &["test", "api"]);
	assert!(
		tests.status == 0 && tests.output.contains("works"),
		"{tests:?}"
	);
	assert_eq!(fa(&root, &["build", "api"]), outcome(0, "", ""));
	let mut process = Command::new(fa_driver::bun().unwrap());
	process.arg(api.join("build/bun/main.js")).arg("Dee");
	assert_eq!(finish(&mut process), outcome(7, "Hello Dee\n", ""));
	assert!(!root.join("dependencies.lock").exists());
	fs::write(
		api.join("scripts/show.fa"),
		"console.log(deps.tools.hello(\"Bea\"))\n",
	)
	.unwrap();
	let hidden = fa(&api, &["check"]);
	assert!(
		hidden.status == 1
			&& hidden.errors.contains("tools")
			&& !hidden.errors.contains("domain/library"),
		"{hidden:?}"
	);
}

#[test]
fn workspace_library_aliases_share_one_instance_and_keep_their_own_roots() {
	let root = folder(
		"workspace-aliases",
		&[
			("workspace.fa", "export = { targets = [\"bun\"] }\n"),
			(
				"dependencies.fa",
				"export = { defaults = \"./packages/base\" }\n",
			),
			("packages/app/package.fa", "export = { name = \"tool\" }\n"),
			(
				"packages/app/dependencies.fa",
				"export = { left = \"../base\", right = \"../base\", defaults = \"../other\" }\n",
			),
			(
				"packages/app/application/main.fa",
				"export function = () => { console.log(deps.left.total, deps.right.total, deps.defaults.total) }\n",
			),
			("packages/app/library/local.fa", "export = 100\n"),
			("packages/base/package.fa", "export = { name = \"base\" }\n"),
			("packages/base/library/local.fa", "export = 3\n"),
			(
				"packages/base/library/total.fa",
				"export = do { console.log(\"init\")\nfolder.local }\n",
			),
			(
				"packages/other/package.fa",
				"export = { name = \"other\" }\n",
			),
			(
				"packages/other/library/total.fa",
				"export = deps.defaults.total + 1\n",
			),
		],
	);
	assert_eq!(fa(&root, &["run", "tool"]), outcome(0, "init\n3 3 4\n", ""));
}

#[test]
fn dependency_manifest_errors_name_the_key_and_the_path() {
	let root = folder(
		"workspace-errors",
		&[
			("workspace.fa", "export = { targets = [\"bun\"] }\n"),
			(
				"packages/shared/package.fa",
				"export = { name = \"shared\" }\n",
			),
			("packages/shared/library/example.fa", "export = 1\n"),
			("packages/tool/package.fa", "export = { name = \"tool\" }\n"),
			("packages/tool/library/example.fa", "export = 3\n"),
		],
	);
	let package = root.join("packages/tool");
	for (source, code, name) in [
		("export = { wrong = 1 }\n", "E-TYPE-1", "wrong"),
		("export = { missing = \"../none\" }\n", "DEP008", "missing"),
		(
			"export = { other = \"github:owner/project@4\" }\n",
			"E-LEVEL-1",
			"other",
		),
	] {
		fs::write(package.join("dependencies.fa"), source).unwrap();
		for args in [
			&["check"][..],
			&["check", "dependencies.fa"],
			&["build"],
			&["test"],
		] {
			let result = fa(&package, args);
			assert!(
				result.status == 1
					&& result.errors.contains(code)
					&& result.errors.contains(name)
					&& result.errors.contains("dependencies.fa"),
				"{args:?} {result:?}"
			);
		}
	}
}

#[test]
fn checking_a_manifest_reports_a_missing_file_and_incompatible_targets() {
	let root = folder(
		"manifest-diagnostics",
		&[
			("workspace.fa", "export = { targets = [\"bun\"] }\n"),
			(
				"packages/shared/package.fa",
				"export = { name = \"shared\", targets = [\"web\"] }\n",
			),
			("packages/shared/library/example.fa", "export = 1\n"),
			("packages/tool/package.fa", "export = { name = \"tool\" }\n"),
			("packages/tool/library/example.fa", "export = 3\n"),
		],
	);
	let tool = root.join("packages/tool");
	let missing = fa(&tool, &["check", "dependencies.fa"]);
	assert!(
		missing.status == 1 && missing.errors.contains("dependencies.fa"),
		"{missing:?}"
	);
	fs::write(
		tool.join("dependencies.fa"),
		"export = { shared = \"../shared\" }\n",
	)
	.unwrap();
	let incompatible = fa(&tool, &["check"]);
	assert!(
		incompatible.status == 1 && incompatible.errors.contains("DEP009"),
		"{incompatible:?}"
	);
}

#[test]
fn tests_only_see_their_library_dependency_when_referenced() {
	let root = folder(
		"manifest-tests",
		&[
			("workspace.fa", "export = { targets = [\"bun\"] }\n"),
			(
				"packages/shared/package.fa",
				"export = { name = \"shared\" }\n",
			),
			(
				"packages/shared/library/start.fa",
				"export = do { console.log(\"init shared\")\n42 }\n",
			),
			("packages/tool/package.fa", "export = { name = \"tool\" }\n"),
			(
				"packages/tool/dependencies.fa",
				"export = { shared = \"../shared\" }\n",
			),
			(
				"packages/tool/application/main.fa",
				"export function = () => { console.log(\"running\") }\n",
			),
			(
				"packages/tool/application/main.test.fa",
				"test \"start\" { assert deps.shared.start == 42 }\n",
			),
		],
	);
	assert_eq!(fa(&root, &["run", "tool"]), outcome(0, "running\n", ""));
	let test = fa(&root, &["test", "tool"]);
	assert!(
		test.status == 0 && test.output.contains("init shared"),
		"{test:?}"
	);
	assert_eq!(fa(&root, &["build", "tool"]), outcome(0, "", ""));
	assert!(!read(root.join("packages/tool/build/bun/main.js")).contains("init shared"));
}

#[test]
fn application_library_is_reserved_and_grouped_scripts_share_one_scope() {
	for (key, code, files) in [
		(
			"reserved",
			"MOD019",
			[
				("application/(tools)/library.fa", "export = 3\n"),
				("application/main.fa", "export function = () => {}\n"),
			],
		),
		(
			"scripts",
			"MOD003",
			[
				("scripts/demo.fa", HELLO),
				("scripts/(other)/demo.fa", HELLO),
			],
		),
	] {
		let mut sources = vec![("package.fa", "export = { name = \"tool\" }\n")];
		sources.extend(files);
		let root = folder(&format!("reserved-{key}"), &sources);
		let checked = fa(&root, &["check"]);
		assert!(
			checked.status == 1 && checked.errors.contains(code),
			"{key} {checked:?}"
		);
	}
}

#[test]
fn explicit_package_files_resolve_relative_paths_from_any_subdirectory() {
	let root = folder(
		"relative-package-files",
		&[
			("package.fa", "export = { name = \"tool\" }\n"),
			("library/dependencies.fa", "export = 3\n"),
			(
				"application/main.fa",
				"export function = () => { console.log(library.dependencies) }\n",
			),
		],
	);
	assert_eq!(
		fa(&root, &["check", "library/dependencies.fa"]),
		outcome(0, "", "")
	);
	assert_eq!(
		fa(&root, &["run", "application/../application/main.fa"]),
		outcome(0, "3\n", "")
	);
	assert_eq!(
		fa(&root.join("library"), &["run", ".."]),
		outcome(0, "3\n", "")
	);
	assert_eq!(
		fa(&root.join("library"), &["run", "../application/main.fa"]),
		outcome(0, "3\n", "")
	);
}

#[test]
fn a_package_cannot_contain_another_package_in_a_source_folder() {
	let root = folder(
		"source-subpackage",
		&[
			("package.fa", "export = { name = \"tool\" }\n"),
			(
				"library/nested/package.fa",
				"export = { name = \"nested\" }\n",
			),
			("application/main.fa", "export function = () => {}\n"),
		],
	);
	for directory in [root.clone(), root.join("library/nested")] {
		let result = fa(&directory, &["check"]);
		assert!(
			result.status == 1 && result.errors.contains("CFG006"),
			"{result:?}"
		);
	}
}

#[test]
fn checking_a_consumer_loads_only_dependencies_its_modules_actually_use() {
	let root = folder(
		"dependency-requests",
		&[
			("workspace.fa", "export = { targets = [\"bun\"] }\n"),
			(
				"packages/tools/package.fa",
				"export = { name = \"tools\" }\n",
			),
			("packages/tools/library/unused.fa", SYNTAX_ERROR),
			("packages/tools/library/math/broken.fa", TYPE_ERROR),
			(
				"packages/tools/library/math/(operations)/twice.fa",
				"export function = (x: Integer): Integer => folder.times(x, root.factor)\n",
			),
			("packages/tools/library/factor.fa", "export = 2\n"),
			(
				"packages/tools/library/math/times.fa",
				"export function = (x: Integer, y: Integer): Integer => x * y\n",
			),
			(
				"packages/ignored/package.fa",
				"export = { name = \"ignored\" }\n",
			),
			("packages/ignored/library/bad.fa", SYNTAX_ERROR),
			("packages/app/package.fa", "export = { name = \"app\" }\n"),
			(
				"packages/app/dependencies.fa",
				"export = { tools = \"../tools\", shadow = \"../ignored\" }\n",
			),
			(
				"packages/app/library/twice.fa",
				"use { twice as double } = deps.tools.math\nexport function = (value: Integer): Integer => double(value)\n",
			),
			(
				"packages/app/application/main.fa",
				"export function = () => { let shadow = { bad = 5 }\nconsole.log(library.twice(shadow.bad), deps.tools.math.twice(7)) }\n",
			),
		],
	);
	for args in [&["check", "app"][..], &["build", "app"]] {
		assert_eq!(fa(&root, args), outcome(0, "", ""));
	}
	assert_eq!(fa(&root, &["run", "app"]), outcome(0, "10 14\n", ""));
	let all = fa(&root, &["check", "tools"]);
	assert!(
		all.status == 1 && all.errors.contains("unused.fa"),
		"{all:?}"
	);
	fs::write(
		root.join("packages/app/application/main.fa"),
		"export function = () => { console.log(deps.tools.math.broken) }\n",
	)
	.unwrap();
	let bad = fa(&root, &["check", "app"]);
	assert!(
		bad.status == 1 && bad.errors.contains("broken.fa") && !bad.errors.contains("unused.fa"),
		"{bad:?}"
	);
}

#[test]
fn a_new_dependency_request_keeps_independent_diagnostics() {
	let root = folder(
		"dependency-errors",
		&[
			("workspace.fa", "export = {}\n"),
			(
				"packages/tools/package.fa",
				"export = { name = \"tools\" }\n",
			),
			(
				"packages/tools/library/double.fa",
				"export function = (value: Integer): Integer => 2 * value\n",
			),
			("packages/app/package.fa", "export = { name = \"app\" }\n"),
			(
				"packages/app/dependencies.fa",
				"export = { tools = \"../tools\" }\n",
			),
			(
				"packages/app/application/main.fa",
				"export function = () => { let x: String = 3\nconsole.log(deps.tools.double(\"bad\"), x) }\n",
			),
		],
	);
	let bad = fa(&root, &["check", "app"]);
	assert!(
		bad.status == 1 && bad.errors.matches("E-TYPE-1").count() == 2,
		"{bad:?}"
	);
	fs::write(root.join("packages/tools/library/double.fa"), [0xff]).unwrap();
	let unreadable = fa(&root, &["check", "app"]);
	assert!(
		unreadable.status == 1
			&& unreadable.errors.contains("double.fa")
			&& unreadable.errors.contains("UTF-8"),
		"{unreadable:?}"
	);
}

#[path = "command/compile_time.rs"]
mod compile_time;

#[path = "command/foreign.rs"]
mod foreign;

#[path = "command/guides.rs"]
mod guides;

#[path = "command/module_paths.rs"]
mod module_paths;
