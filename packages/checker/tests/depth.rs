//! Deep code: the checker refuses what nests deeper than `MAXIMUM_DEPTH` with `E-LIMIT-1`,
//! accepts what stays under it, and neither checking nor dropping the result overflows the
//! stack of a test thread.

use fa_checker::checked::MAXIMUM_DEPTH;
use fa_checker::{Checked, Target, check};

fn checked(source: &str) -> Checked {
	let tree = fa_parser::parse(source);
	assert!(!tree.has_errors(), "the parser refused the source");
	check(&tree, Target::JavaScript)
}

fn codes(checked: &Checked) -> Vec<&str> {
	checked
		.diagnostics
		.iter()
		.filter_map(|diagnostic| diagnostic.code)
		.collect()
}

fn assert_refused(source: &str) {
	let checked = checked(source);
	assert!(checked.program.is_none());
	let codes = codes(&checked);
	assert_eq!(
		codes.iter().filter(|code| **code == "E-LIMIT-1").count(),
		1,
		"{codes:?}"
	);
	assert!(
		codes
			.iter()
			.all(|code| matches!(*code, "E-LIMIT-1" | "W-BOOL-1")),
		"{codes:?}"
	);
}

fn assert_accepted(source: &str) {
	let checked = checked(source);
	let codes = codes(&checked);
	assert!(checked.program.is_some(), "{codes:?}");
}

fn chain(head: &str, link: &str, count: usize, tail: &str) -> String {
	format!("{head}{}{tail}\n", link.repeat(count))
}

#[test]
fn a_long_chain_of_inferred_functions_is_accepted() {
	let mut source = String::new();
	for position in 0..302 {
		source.push_str(&format!(
			"function f{position} = () => f{}()\n",
			position + 1
		));
	}
	source.push_str("function f302 = () => 1\nconsole.log(f0())\n");
	assert_accepted(&source);
}

#[test]
fn a_long_else_if_chain_is_refused() {
	assert_refused(&chain("", "if true {} else ", 535, "{}"));
}

#[test]
fn a_long_sum_is_refused() {
	assert_refused(&chain("", "1 + ", 16_258, "1"));
	assert_refused(&chain("let x = ", "1 + ", 21_747, "1"));
	assert_refused(&chain("let x = ", "true and ", 50_000, "true"));
}

/// `count` blocks, each inside the one before, around `code`.
fn nested_blocks(count: usize, code: &str) -> String {
	format!(
		"{}{code}\n{}",
		"if 1 < 2 {\n".repeat(count),
		"}\n".repeat(count)
	)
}

#[test]
fn deep_code_under_the_limit_is_accepted() {
	let depth = MAXIMUM_DEPTH - 10;
	assert_accepted(&chain("let x = ", "1 + ", depth, "1"));
	assert_accepted(&chain(
		"let x = ",
		"if 1 < 2 { 1 } else ",
		depth / 3,
		"{ 2 }",
	));
	// the deepest blocks that the parser accepts
	assert_accepted(&nested_blocks(124, "console.log(1)"));
}

#[test]
fn blocks_and_chains_add_up() {
	assert_refused(&nested_blocks(
		100,
		&chain("console.log(", "1 + ", 100, "1)"),
	));
}
