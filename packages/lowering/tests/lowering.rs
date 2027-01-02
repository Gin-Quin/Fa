use std::env;
use std::fs;
use std::path::Path;

use fa_checker::checked::MAXIMUM_DEPTH;
use fa_checker::{Target, check};
use fa_conformance::{on_every_core, programs};
use fa_parser::parse;

fn validated(path: &Path, target: Target, golden: bool) -> Option<String> {
	let source = fs::read_to_string(path).unwrap();
	let file = path.file_name().unwrap().to_string_lossy();
	lowered(&source, &file, target, golden)
}

/// The text of the lowered program, which must be valid and read back as itself. A source
/// with a syntax error is never lowered, as in the driver. An example reports only the
/// diagnostics it announces, like `-- warning: W-DO-2`.
fn lowered(source: &str, file: &str, target: Target, golden: bool) -> Option<String> {
	let tree = parse(source);
	let checked = fa_checker::check_file(&tree, target, file);
	let announced = fa_conformance::expectations(&tree)
		.map(|expectations| expectations.diagnostics)
		.unwrap_or_default();
	let is_announced = |diagnostic: &&fa_parser::Diagnostic| {
		let code = diagnostic.code.unwrap_or_default();
		announced.iter().any(|expected| expected.code == code)
	};
	let mut reported = tree.diagnostics.iter().chain(&checked.diagnostics);
	if golden && let Some(diagnostic) = reported.find(|diagnostic| !is_announced(diagnostic)) {
		panic!("{file} ({target:?}): {diagnostic:?}");
	}
	if tree.has_errors() {
		return None;
	}
	let lowered = match fa_lowering::lower(&checked.program?, file, &tree.source_map) {
		Ok(program) => program,
		Err(errors) => {
			if golden
				|| (target == Target::Bun
					&& file.contains("conformance")
					&& !errors.iter().all(|e| is_announced(&e)))
			{
				panic!("{file} ({target:?}): {errors:?}");
			}
			return None;
		}
	};
	if let Err(errors) = fa_ir::validate(&lowered) {
		panic!("{file} ({target:?}): {errors:#?}\n{lowered}");
	}
	let text = lowered.to_string();
	// The text numbers the declarations that the program identifies.
	let parsed = fa_ir::parse(&text).map(|program| program.to_string());
	assert_eq!(parsed.as_ref(), Ok(&text), "{file} ({target:?})");
	Some(text)
}

#[test]
fn every_accepted_program_lowers_to_valid_intermediate_representation_on_each_target() {
	let mut folders = fa_conformance::levels();
	folders.push("../checker/tests/cases".into());
	for folder in folders {
		let files = programs(&folder);
		let folder = folder.display();
		for target in [Target::Bun, Target::Native] {
			let accepted = on_every_core(&files, |path| validated(path, target, false).is_some())
				.into_iter()
				.filter(|&is_accepted| is_accepted)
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

/// The checker bounds how deep the code nests, the intermediate representation how deep its
/// blocks nest: whatever the first accepts must fit the second. Each shape grows until it is
/// refused, and every accepted size must lower to a valid program.
#[test]
fn the_deepest_accepted_code_lowers_to_valid_intermediate_representation() {
	let comparisons = format!("console.log(1{})\n", " < 2".repeat(130));
	// the start, what opens a level, the middle, what closes a level
	let shapes = [
		("", "if 1 < 2 {\n", "console.log(1)\n", "}\n"),
		("", "if 1 < 2 {\n", comparisons.as_str(), "}\n"),
		("", "loop {\n", "break\n", "}\n"),
		("let x = ", "if 1 < 2 { 1 } else { ", "2", " }"),
		(
			"type Shape = Union { Labelled = String, Point }\nfunction show = (shape: Shape.Labelled) => ",
			"when shape is { Shape.Labelled as text => ",
			"text",
			" }",
		),
		("let x = ", "true and (", "true", ")"),
		("let x = ", "true or ", "true", ""),
		("let x = 1", " < 2", "", ""),
		("while 1", " < 2", " { console.log(1) }", ""),
		(
			"",
			"if 1 < 2 { console.log(1) } else ",
			"{ console.log(2) }",
			"",
		),
		("let x = ", "if 1 < 2 { 1 } else ", "{ 2 }", ""),
	];
	let limit = MAXIMUM_DEPTH + 8;
	let sizes: Vec<_> = (1..=limit).collect();
	for (start, open, middle, close) in shapes {
		let accepted = on_every_core(&sizes, |&size| {
			let source = format!(
				"{start}{}{middle}{}\n",
				open.repeat(size),
				close.repeat(size)
			);
			lowered(&source, "deep.fa", Target::Bun, false).is_some()
		});
		let deepest = accepted.iter().rposition(|&is_accepted| is_accepted);
		assert!(
			deepest.is_some_and(|deepest| sizes[deepest] < limit),
			"{open:?}: the deepest accepted size is {deepest:?}"
		);
	}
}

/// Each function uses the previous one twice. What one level needs is known once, whatever the number
/// of ways that lead to it: with a cost that doubles at each level, this test would never end.
#[test]
fn functions_that_use_another_one_twice_lower_without_doubling_the_work() {
	let levels = 1..40;
	let mut nested = String::from(
		"function run = () => {\nstate rows = [0]\nfunction f0 = () => rows.push(1)\n",
	);
	for level in levels.clone() {
		let previous = level - 1;
		nested.push_str(&format!(
			"function f{level} = () => {{\nf{previous}()\nf{previous}()\n}}\n"
		));
	}
	nested.push_str("watch { f39() }\n}\nrun()\n");
	let mut parts = String::from(
		"type Node = { state count: Integer, left: Array<Node>, right: Array<Node> }\n",
	);
	parts.push_str(
		"function f0 = (node: Node): Subscription => watch { console.log(node.count) }\n",
	);
	for level in levels {
		let previous = level - 1;
		parts.push_str(&format!(
			"function f{level} = (node: Node): Subscription => {{\n\
			for child in node.left {{ return f{previous}(child) }}\n\
			for child in node.right {{ return f{previous}(child) }}\n\
			f0(node)\n}}\n"
		));
	}
	parts
		.push_str("let node = Node { count = 0, left = [], right = [] }\nlet _block = f39(node)\n");
	for source in [nested, parts] {
		assert!(lowered(&source, "levels.fa", Target::Bun, true).is_some());
	}
}

/// Each value reads the one before, so its observer follows all of them. The work for one observer
/// or for one statement must not grow with the places that all the observers follow: this test would
/// take minutes.
#[test]
fn a_long_chain_of_derived_values_lowers_quickly() {
	let mut chain = String::from("state count = 0\nderived d0 = count\n");
	for link in 1..200 {
		chain.push_str(&format!(
			"derived d{link} = d{} + 1\nwatch {{ if d{link} > 500 {{ console.log(count) }} }}\n",
			link - 1
		));
	}
	let in_function = format!("async function run = () => {{\n{chain}}}\nawait run()\n");
	for source in [chain, in_function] {
		assert!(lowered(&source, "chain.fa", Target::Bun, true).is_some());
	}
}

#[test]
fn each_example_lowers_exactly_as_written() {
	let files = programs(Path::new("tests/programs"));
	assert!(!files.is_empty());
	for path in files {
		compare(&path, Target::Bun, "ir");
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
	let mut program = check(&tree, Target::Bun).program.unwrap();
	let lower = |program: &fa_checker::Program| {
		fa_lowering::lower(program, "empty.fa", &tree.source_map).unwrap()
	};
	let literal = lower(&program);
	let [Statement::Declare { value, .. }] = program.entry.block.statements.as_mut_slice() else {
		panic!("expected a declaration");
	};
	value.kind = ExpressionKind::Template(Vec::new());
	let template = lower(&program);
	assert_eq!(fa_ir::validate(&template), Ok(()));
	assert_eq!(template, literal);
}

#[test]
fn an_ownership_error_names_a_place_as_written() {
	let cases = [
		(
			"do { let list = [0] }\ndo {\n\tmutable list = [0]\n\tlet second = list\n\tlist.push(1)\n}",
			"`copy list`",
		),
		(
			"type Choice = Union {\n\tMany = { items: Array<Integer> }\n\tEmpty\n}\n\
			function read = (choice: Choice): Array<Integer> =>\n\
			\tif choice is Choice.Many { choice.items } else { [] }",
			"`copy choice.items`",
		),
		(
			"function read = (table: Map<String, Array<Integer>>): Array<Integer> => table.get(\"a\") ?? []",
			"`copy table[…]`",
		),
		(
			"function read = (items: Array<Integer>): Array<Integer> => {\n\
			\tderived doubled = items.map((item) => item * 2)\n\
			\tmutable first = doubled\n\tfirst.push(0)\n\tdoubled\n}",
			"`copy doubled`",
		),
	];
	for (source, name) in cases {
		let tree = parse(source);
		let program = check(&tree, Target::Bun).program.unwrap();
		let errors = fa_lowering::lower(&program, "names.fa", &tree.source_map).unwrap_err();
		assert!(errors[0].message.contains(name), "{errors:?}");
	}
}

#[test]
fn nested_iterations_only_copy_the_borrowed_parameter() {
	let source = include_str!("../../../conformance/level-3/moves/iteration-nested.fa");
	for target in [Target::Bun, Target::Native] {
		let ir = lowered(source, "iteration-nested.fa", target, true).unwrap();
		assert_eq!(ir.matches("copy(").count(), 1, "{ir}");
		assert!(ir.contains("copy(parts)"), "{ir}");
		for name in ["rest", "part", "item", "rows", "row"] {
			assert!(ir.contains(&format!("move({name})")), "{ir}");
		}
	}
}
