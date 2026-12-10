//! A standalone program shares its module with the runtime helpers it
//! inlines, and with their private top-level bindings (`faJsonConvert`,
//! `faLaterQueue`). A Fa function named after one of them is the one
//! renamed: the runtime keeps its own. The program is generated from the
//! bindings the extraction of the helpers finds, so it can't go stale. It
//! runs on Bun and Node when they are installed (skipped with a message
//! otherwise).

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::Command;

use fa_codegen_js::runtime::helpers;
use fa_codegen_js::{Options, Target, generate};

/// The top-level bindings of the helpers that aren't the helpers themselves.
fn private_bindings() -> Vec<&'static str> {
	helpers()
		.iter()
		.flat_map(|helper| {
			helper
				.bindings
				.iter()
				.copied()
				.filter(move |binding| *binding != helper.name)
		})
		.collect()
}

/// A program that inlines the helpers declaring `bindings` (JSON, reactive
/// fields, the coop budget of an async loop), and declares a function named
/// after each binding, which returns its position.
fn test_program(bindings: &[&str]) -> String {
	let mut program = String::from(
		"use { Json } = std.json
use { sleep } = std.time

type Counter = { label: String, state count: Integer }
type Point = { x: Integer, y: Integer }

async function total = (): Integer => {
	mutable sum = 0
	for value in 1..=3 {
		await sleep(1)
		sum += value
	}
	sum
}

let parsed: Integer = try Json.parse(\"1\")
let fromBytes: Integer = try Json.parse(Bytes.from([50]))
let point: Point = try Json.parse(\"{{\\\"x\\\": 3, \\\"y\\\": 4}}\")
console.log(parsed, fromBytes, point.x, point.y, Json.stringify(point))
mutable counter = Counter { label = \"clicks\", count = 1 }
let subscription = watch {
	console.log(\"count {counter.count}\")
}
counter.count = 2
await Task.yield()
subscription.stop()
console.log(await total())
",
	);
	for (position, binding) in bindings.iter().enumerate() {
		writeln!(program, "function {binding} = (): Integer => {position}").unwrap();
	}
	let calls: Vec<String> = bindings
		.iter()
		.map(|binding| format!("{binding}()"))
		.collect();
	writeln!(program, "console.log({})", calls.join(", ")).unwrap();
	program
}

/// Whether the code declares `name` at its top level.
fn test_declares(code: &str, name: &str) -> bool {
	code.lines().any(|line| {
		["function ", "const ", "let "].iter().any(|keyword| {
			line.strip_prefix(keyword)
				.and_then(|rest| rest.strip_prefix(name))
				.is_some_and(|rest| rest.starts_with(['(', ' ', ';']))
		})
	})
}

fn find_runner(installed: &str, command: &str) -> Option<PathBuf> {
	let path = PathBuf::from(std::env::var_os("HOME")?).join(installed);
	if path.is_file() {
		return Some(path);
	}
	let found = Command::new(command).arg("--version").output();
	found
		.ok()
		.filter(|output| output.status.success())
		.map(|_| PathBuf::from(command))
}

#[test]
fn a_function_named_after_a_private_binding_of_the_runtime_is_renamed() {
	let bindings = private_bindings();
	assert!(
		bindings.contains(&"faJsonConvert") && bindings.contains(&"faLaterQueue"),
		"the extraction misses private bindings: {bindings:?}"
	);
	let program = test_program(&bindings);
	let positions: Vec<String> = (0..bindings.len()).map(|index| index.to_string()).collect();
	let expected = format!(
		"1 2 3 4 {{\"x\":3,\"y\":4}}\ncount 1\ncount 2\n6\n{}",
		positions.join(" ")
	);
	for (target, installed, command) in [
		(Target::Bun, ".bun/bin/bun", "bun"),
		(Target::Node, ".local/bin/node", "node"),
	] {
		let (mut session, file) = fa_analyzer::analyze_source(&program);
		let output = generate(&mut session, file, &Options::new(target, "main.fa"))
			.unwrap_or_else(|error| panic!("the program doesn't compile:\n{error}\n{program}"));
		for binding in &bindings {
			assert!(
				test_declares(&output.code, binding),
				"the program doesn't inline the helper declaring `{binding}`: extend `test_program`"
			);
		}
		let Some(runner) = find_runner(installed, command) else {
			eprintln!("skipped: {command} is not installed");
			continue;
		};
		let directory =
			std::env::temp_dir().join(format!("fa-runtime-names-{}-{command}", std::process::id()));
		std::fs::create_dir_all(&directory).unwrap();
		let path = directory.join("main.mjs");
		std::fs::write(&path, &output.code).unwrap();
		let result = Command::new(runner).arg(&path).output().unwrap();
		std::fs::remove_dir_all(&directory).unwrap();
		assert!(
			result.status.success(),
			"the program failed on {command}:\n{}",
			String::from_utf8_lossy(&result.stderr)
		);
		assert_eq!(
			String::from_utf8_lossy(&result.stdout).trim(),
			expected,
			"on {command}"
		);
	}
}
