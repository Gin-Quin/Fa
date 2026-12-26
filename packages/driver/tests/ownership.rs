//! Exercise the public contract independently from the body.

use std::fs;
use std::path::Path;

use fa_driver::{Project, Session, Target};

#[test]
fn an_exported_effect_reaches_the_unchanged_caller_through_a_stored_alias() {
	let caller = "\
use change = folder.api.choose
let stored = change
mutable player = { score = 1, tasks = [3] }
use first = player.tasks[0]
stored(player)
console.log(first)
";
	check_interface_change(
		"effect-interface",
		caller,
		6,
		"export function = (p: { score: Integer, tasks: Array<Integer> }) mutates $path => { p.score = 0 }",
		"p.score",
		"p",
	);
}

#[test]
fn the_owner_path_of_a_reexported_reference_is_part_of_its_contract() {
	// Both signatures admit `none`. Only the owner path changes.
	let caller = "\
use { choose as pick } = folder.api
let stored = pick
mutable first = [1]
mutable second = [2]
use item = stored(first, second)
first.clear()
console.log(item)
";
	check_interface_change(
		"owner-interface",
		caller,
		7,
		"export function = (_a: Array<Integer>, _b: Array<Integer>): (Integer in $path)? => none",
		"_b",
		"_a",
	);
}

fn check_interface_change(
	name: &str,
	caller: &str,
	location: usize,
	declaration: &str,
	valid: &str,
	invalid: &str,
) {
	let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
	fs::create_dir_all(&directory).unwrap();
	let entry = directory.join("main.fa");
	let dependency = directory.join("update.fa");
	fs::write(&entry, caller).unwrap();
	fs::write(
		directory.join("api.fa"),
		"export namespace = { use choose = folder.update }\n",
	)
	.unwrap();
	let mut session = Session::default();
	let mut compile = |path: &str| {
		fs::write(&dependency, declaration.replace("$path", path)).unwrap();
		let project = Project::standalone(&entry).unwrap();
		let retained = project
			.compile_in(&mut session, Target::JavaScript, true)
			.unwrap();
		let alone = project.compile(Target::JavaScript, true).unwrap();
		assert_eq!(alone.diagnostics, retained.diagnostics);
		assert_eq!(alone.program, retained.program);
		retained
	};
	let initial = compile(valid);
	assert!(initial.program.is_some(), "{:?}", initial.diagnostics);
	let changed = compile(invalid);
	assert!(changed.program.is_none());
	let [error] = &changed.diagnostics[..] else {
		panic!("{:?}", changed.diagnostics)
	};
	assert_eq!(error.code, Some("REF001"));
	let (file, line, _) = changed
		.source_map
		.file_position(&changed.file, error.span.start);
	assert_eq!(Path::new(file), entry);
	assert_eq!(line + 1, location);
	assert_eq!(fs::read_to_string(&entry).unwrap(), caller);
	assert!(compile(valid).program.is_some());
}

#[test]
fn the_number_of_resources_does_not_increase_javascript_nesting() {
	let mut source =
		String::from("type Handle = { id: Integer, function destroy = (self) => {} }\ndo {\n");
	for i in 0..256 {
		source.push_str(&format!("let _item{i} = Handle {{ id = {i} }}\n"));
	}
	source.push_str("console.log(42)\n}\n");
	let compilation = fa_driver::compile(&source, "scope.foreign.fa", Target::JavaScript).unwrap();
	let program = compilation.program.expect("valid resource declarations");
	let output = fa_driver::javascript(&program).unwrap();
	assert_eq!(output.matches("finally {").count(), 1);
}

#[test]
fn a_temporary_that_always_moves_does_not_need_a_cleanup_guard() {
	let source = "type Handle = { id: Integer, function destroy = (self) => {} }\nlet items = [Handle { id = 1 }, Handle { id = 2 }]\nconsole.log(items.length)\n";
	let program = fa_driver::compile(source, "transfer.foreign.fa", Target::JavaScript)
		.unwrap()
		.program
		.unwrap();
	let ir = program.to_string();
	assert_eq!(ir.matches("defer_drop(").count(), 1, "{ir}");
	assert!(ir.contains("defer_drop(items,"));
}
