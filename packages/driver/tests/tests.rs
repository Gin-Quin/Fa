//! A test file is compiled once. Every body starts at its own entry, in every engine
//! and either style of JavaScript. The CLI decides which entries to request.

use std::fs;
use std::path::Path;
use std::process::Command;

use fa_codegen_js::Style;
use fa_codegen_native::{Linker, Options};
use fa_driver::{Target, bun, compile, interpret_test};

#[test]
fn the_engines_agree_on_each_entry_and_distinguish_a_failure_from_a_stop() {
	let source = r#"type Problem = Errors { Missing }
function increment = (value: Integer) => value + 1
mutable count = 0
test "write" {
	count += 1
	console.log(count)
}
test "read" { console.log(count) }
test "compare" { assert [count, 1] == [1, 2] }
test "throw" { throw Problem.Missing }
test "stop" { console.log(increment(9_007_199_254_740_991)) }
"#;
	let compilation = compile(source, "example.test.fa", Target::JavaScript).unwrap();
	assert!(
		!compilation.has_errors(),
		"{}",
		compilation.rendered_diagnostics()
	);
	let program = compilation.program.unwrap();
	let expected = [
		("write", 0, "1\n", ""),
		("read", 0, "0\n", ""),
		(
			"compare",
			1,
			"",
			"stop: assertion failed: [count, 1] == [1, 2]\n  left: [0, 1]\n  right: [1, 2]\n  at example.test.fa:9:18\n",
		),
		("throw", 1, "", "error: Problem.Missing\n"),
		(
			"stop",
			101,
			"",
			"stop: integer overflow: 9007199254740992 doesn't fit in Integer\n  at example.test.fa:2:42\n",
		),
	];
	check_entries("test-entries.js", &program, &expected);
}

#[test]
fn the_test_selector_is_private_to_the_runner() {
	let program = fa_ir::parse(
		r#"file "args.test.fa"
entry %entry
test "arguments" %test0 at 1:1

function %test0(): Void {
	local args: Array<String> = arguments()
	call console.log(args)
}

function %entry(): Void {
}
"#,
	)
	.unwrap();
	fa_ir::validate(&program).unwrap();
	check_entries("test-args.js", &program, &[("arguments", 0, "[]\n", "")]);
}

#[test]
fn checking_an_unused_generic_method_preserves_the_test_entries() {
	let source = r#"type Box<Item> = {
	item: Item
	function keep = <Other>(self, value: Other): Other => {
		console.log(self.item)
		value
	}
}
let current: Box<Array<Integer>> = { item = [3] }
test "first" { console.log(current.item) }
test "second" { console.log(current.item.length) }
"#;
	let compilation = compile(source, "generic.test.fa", Target::JavaScript).unwrap();
	assert!(
		!compilation.has_errors(),
		"{}",
		compilation.rendered_diagnostics()
	);
	let program = compilation.program.unwrap();
	assert!(!program.to_string().contains("function keep"));
	check_entries(
		"generic-tests.js",
		&program,
		&[("first", 0, "[3]\n", ""), ("second", 0, "1\n", "")],
	);
}

fn check_entries(file: &str, program: &fa_ir::Program, expected: &[(&str, i32, &str, &str)]) {
	assert_eq!(program.tests.len(), expected.len());
	let module = Path::new(env!("CARGO_TARGET_TMPDIR")).join(file);
	for (index, (name, status, output, errors)) in expected.iter().enumerate() {
		assert_eq!(program.tests[index].name, *name);
		let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
		assert_eq!(
			interpret_test(program, index, &mut stdout, &mut stderr),
			*status
		);
		assert_eq!(String::from_utf8_lossy(&stdout), *output);
		assert_eq!(String::from_utf8_lossy(&stderr), *errors);
	}
	for style in [Style::Direct, Style::Presented] {
		let javascript = fa_codegen_js::generate(program, style).unwrap();
		fs::write(&module, &javascript).unwrap();
		let command = || {
			let mut command = Command::new(bun().unwrap());
			command.arg(&module).env_remove("FORCE_COLOR");
			command
		};
		run_entries(command, &javascript, expected);
	}
	let executable = module.with_extension("native");
	let options = Options {
		checked: true,
		..Options::default()
	};
	Linker::default()
		.build(program, options, &executable)
		.unwrap();
	run_entries(|| Command::new(&executable), "native", expected);
}

fn run_entries(command: impl Fn() -> Command, name: &str, expected: &[(&str, i32, &str, &str)]) {
	for (index, (_, status, output, errors)) in expected.iter().enumerate() {
		let run = command().arg(index.to_string()).output().unwrap();
		assert_eq!(String::from_utf8_lossy(&run.stderr), *errors, "{name}");
		assert_eq!(String::from_utf8_lossy(&run.stdout), *output, "{name}");
		assert_eq!(run.status.code(), Some(*status), "{name}");
	}
}

#[test]
fn namespace_writes_are_visible_to_helpers_in_one_test_only() {
	let source = r#"namespace counter = {
	mutable count = 0
	function read = () => count
	test "write" {
		count += 1
		console.log(read())
	}
	test "read" { console.log(read()) }
}"#;
	let compilation = compile(source, "counter.test.fa", Target::JavaScript).unwrap();
	assert!(
		!compilation.has_errors(),
		"{}",
		compilation.rendered_diagnostics()
	);
	let expected = [
		("counter.write", 0, "1\n", ""),
		("counter.read", 0, "0\n", ""),
	];
	check_entries(
		"test-namespace.js",
		&compilation.program.unwrap(),
		&expected,
	);
}

#[test]
fn a_test_makes_the_sources_that_the_functions_of_another_one_read() {
	let source = r#"state count = 1
derived double = count * 2
let _log = watch { console.log("count {count}") }
test "write" {
	count = 2
	console.log("double {double}")
}
test "read" { console.log("double {double}") }
test "nothing" { console.log("nothing") }"#;
	let compilation = compile(source, "reactive.test.fa", Target::JavaScript).unwrap();
	assert!(
		!compilation.has_errors(),
		"{}",
		compilation.rendered_diagnostics()
	);
	let expected = [
		("write", 0, "count 1\ndouble 4\ncount 2\n", ""),
		("read", 0, "count 1\ndouble 2\n", ""),
		("nothing", 0, "count 1\nnothing\n", ""),
	];
	check_entries("test-reactive.js", &compilation.program.unwrap(), &expected);
}
