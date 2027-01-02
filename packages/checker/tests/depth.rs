//! Deep code: the checker refuses what nests deeper than `MAXIMUM_DEPTH` with `E-LIMIT-1`,
//! accepts what stays under it, and neither checking nor dropping the result overflows the
//! stack of a test thread.

use fa_checker::checked::MAXIMUM_DEPTH;
use fa_checker::{Checked, Target, check};

fn checked(source: &str) -> Checked {
	let tree = fa_parser::parse(source);
	assert!(!tree.has_errors(), "the parser refused the source");
	check(&tree, Target::Bun)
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

/// Each call needs the next body for its inferred result or its condition.
fn call_chain(declaration: &str, count: usize) -> String {
	let mut source = String::new();
	for position in 0..count {
		source.push_str(&format!(
			"{declaration} f{position} = () => f{}()\n",
			position + 1
		));
	}
	source + &format!("{declaration} f{count} = () => true\nconsole.log(f0())\n")
}

#[test]
fn the_first_step_of_an_inference_names_the_function() {
	let source = format!(
		"function f = () => {}g()\nfunction g = () => 1\n",
		"1 + ".repeat(254)
	);
	let checked = checked(&source);
	let [diagnostic] = checked.diagnostics.as_slice() else {
		panic!("not one diagnostic: {:?}", checked.diagnostics);
	};
	assert!(
		diagnostic.message.contains("write the result type of `g`"),
		"{}",
		diagnostic.message
	);
}

#[test]
fn a_long_chain_of_inferred_functions_is_refused() {
	assert_refused(&call_chain("function", 302));
	let checked = checked(&call_chain("function", 302));
	assert!(
		checked.diagnostics[0]
			.message
			.contains("write the result type of `f")
	);
}

#[test]
fn a_chain_of_inferred_functions_under_the_limit_is_accepted() {
	assert_accepted(&call_chain("function", 126));
}

#[test]
fn a_chain_of_predicate_bodies_counts_towards_the_limit() {
	assert_accepted(&call_chain("predicate", 126));
	assert_refused(&call_chain("predicate", 302));
}

#[test]
fn earlier_predicates_still_nest_in_a_later_condition() {
	let mut source = String::from("predicate p0 = () => true\n");
	for position in 1..MAXIMUM_DEPTH {
		source.push_str(&format!(
			"predicate p{position} = () => not p{}()\n",
			position - 1
		));
	}
	assert_accepted(&source);
	source.push_str(&format!(
		"predicate last = () => not p{}()\n",
		MAXIMUM_DEPTH - 1
	));
	assert_refused(&source);
}

/// Each predicate calls the one before twice: with no limit, its condition would double.
#[test]
fn a_predicate_cannot_double_its_condition_at_each_step() {
	let doubling = |count: usize| {
		let mut source = String::from("predicate p0 = (x: Integer, y: Integer) => x < y\n");
		for position in 1..=count {
			source.push_str(&format!(
				"predicate p{position} = (x: Integer, y: Integer) => p{previous}(x, y) or p{previous}(y, x)\n",
				previous = position - 1
			));
		}
		source
	};
	assert_accepted(&doubling(7));
	assert_refused(&doubling(40));
}

/// Saved tests that each read the one before: following the last one walks the chain only as
/// far as the weight limit lets a test be remembered, also from the deepest code.
#[test]
fn a_long_chain_of_saved_tests_is_followed_within_the_limit() {
	let mut source = String::from("function run = (i: Integer) => {\nlet t0 = i < 10\n");
	for position in 1..300 {
		source.push_str(&format!(
			"let t{position} = t{} and i > {position}\n",
			position - 1
		));
	}
	source.push_str("if t299 { console.log(i) }\n");
	source.push_str(&"if i < 5000 {\n".repeat(60));
	source.push_str(&format!(
		"if {}t299 {{ console.log(i) }}\n",
		"true and ".repeat(100)
	));
	source.push_str(&"}\n".repeat(60));
	source.push_str("}\nrun(1)\n");
	assert_accepted(&source);
}

/// Each saved test reads the one before twice: its weight doubles, so it soon stops being
/// remembered.
#[test]
fn saved_tests_that_double_stop_being_remembered() {
	let mut source = String::from("function run = (i: Integer) => {\nlet b0 = i < 10\n");
	for position in 1..=40 {
		let previous = position - 1;
		source.push_str(&format!("let b{position} = b{previous} and b{previous}\n"));
	}
	source.push_str("if b40 { console.log(i) }\nif b6 { console.log(i) }\n}\nrun(1)\n");
	assert_accepted(&source);
}

/// Each body asks for two instances that no other body asked for, so a check that went on after
/// the first refusal would never end.
#[test]
fn endless_instances_are_refused_at_the_first_limit() {
	assert_refused(
		"function grow = <T>(value: T): Integer => grow([value]) + grow({ value })\ngrow(1)\n",
	);
	for (parameter, body) in [
		("_callback", "1 + pair(<T>(_value: T): Integer => 1)"),
		(
			"callback",
			"callback(1) + pair(<T>(_value: T): Integer => pair(<T>(_value: T): Integer => 1))",
		),
	] {
		assert_refused(&format!(
			"function pair = ({parameter}: <T>(value: T) => Integer): Integer => {body}\npair(<T>(_value: T): Integer => 1)\n"
		));
	}
}

#[test]
fn a_long_else_if_chain_is_refused() {
	assert_refused(&chain("", "if true {} else ", 535, "{}"));
	assert_refused(&chain("", "if true {} else ", 3000, "{}"));
}

#[test]
fn code_at_the_limit_reports_it_once() {
	for count in 250..260 {
		for source in [
			chain("let x = ", "1 + ", count, "1"),
			chain("let x = ", "1 < ", count, "1"),
			chain("let x = ", "true and ", count, "true"),
			chain("let b = true\n", "if b {} else ", count, "{}"),
			chain("let b = true\nlet x = ", "if b { 1 } else ", count, "{ 1 }"),
		] {
			let checked = checked(&source);
			let codes = codes(&checked);
			let limits = codes.iter().filter(|code| **code == "E-LIMIT-1").count();
			assert!(limits <= 1, "{count}: {codes:?}");
		}
	}
}

/// A chain counts one level per link and its operands one more, as the checked program nests:
/// a top-level sum of `MAXIMUM_DEPTH` operands is the deepest accepted.
#[test]
fn a_chain_at_the_limit_is_accepted_and_one_link_more_is_refused() {
	for (head, link, tail) in [
		("let x = ", "1 + ", "1"),
		("let x = ", "1 < ", "1"),
		("let x = ", "true and ", "true"),
	] {
		assert_accepted(&chain(head, link, MAXIMUM_DEPTH - 1, tail));
		assert_refused(&chain(head, link, MAXIMUM_DEPTH, tail));
	}
	// each `if` is a link, the last block and its value two levels more
	let head = "let b = true\nlet x = ";
	assert_accepted(&chain(head, "if b { 1 } else ", MAXIMUM_DEPTH - 2, "{ 1 }"));
	assert_refused(&chain(head, "if b { 1 } else ", MAXIMUM_DEPTH - 1, "{ 1 }"));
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

/// `do` blocks and loops nest until the checker or the parser refuses them, without
/// overflowing the stack: a loop value nests four levels with its `break`.
#[test]
fn do_blocks_and_loop_values_nest_down_to_what_the_parser_accepts() {
	for (start, open, middle, close) in [
		("let x = ", "do {\n", "1", "\n}"),
		("", "do {\n", "console.log(1)", "\n}"),
		("let x = ", "loop {\nbreak ", "1", "\n}"),
		("", "loop {\n", "break", "\n}"),
	] {
		let deepest = (1..=MAXIMUM_DEPTH)
			.filter(|&count| {
				let (open, close) = (open.repeat(count), close.repeat(count));
				let source = format!("{start}{open}{middle}{close}\n");
				let tree = fa_parser::parse(&source);
				!tree.has_errors() && check(&tree, Target::Bun).program.is_some()
			})
			.max();
		assert!(
			deepest.is_some_and(|deepest| deepest >= 63),
			"{open:?}: {deepest:?}"
		);
	}
}

fn nested_counters(before_inner: &str) {
	let source = format!(
		"function skip = (): Boolean => false\n{}{}",
		format!("mutable i = 0\nwhile i < 10 {{\ni += 1\n{before_inner}\n").repeat(100),
		"}\n".repeat(100)
	);
	let checked = checked(&source);
	assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
	assert_eq!(checked.program.unwrap().entry.locals.len(), 100);
}

/// The deep call cannot infer the result of `later`, one level too deep: the rehearsal skips
/// its statement, and the next call infers the result. The loop is rehearsed again with it.
#[test]
fn a_result_inferred_during_a_rehearsal_starts_another_pass() {
	let source = format!(
		"function run = () => {{\nmutable value = 0\nwhile value < 1 {{\nvalue += {}later()\nlater()\n}}\nlet small: UInt8 = value\nconsole.log(small)\n}}\nfunction later = () => 10\nrun()\n",
		"1 + ".repeat(253)
	);
	assert_eq!(codes(&checked(&source)), ["E-NUM-14"]);
}

#[test]
fn nested_counters_share_the_passes_of_the_outermost_loop() {
	// Each continue can reach its own loop start even on the first pass, when
	// none of the inner conditions can be false yet.
	nested_counters("if skip() { continue }");
}

#[test]
fn nested_counters_can_depend_on_the_exit_of_the_inner_loop() {
	nested_counters("");
}

#[test]
fn a_depth_error_survives_the_passes_of_a_loop_once() {
	assert_refused(&chain(
		"mutable i = 0\nwhile i < 10 {\ni += 1\n",
		"1 + ",
		300,
		"1\n}",
	));
}

#[test]
fn blocks_and_chains_add_up() {
	assert_refused(&nested_blocks(
		100,
		&chain("console.log(", "1 + ", 100, "1)"),
	));
}

#[test]
fn nested_ranges_share_the_passes_of_the_outermost_loop() {
	let source = format!(
		"{}console.log(1)\n{}",
		"for 0..2 {\n".repeat(124),
		"}\n".repeat(124)
	);
	assert_accepted(&source);
	assert_refused(&chain("for 0..2 {\n", "1 + ", MAXIMUM_DEPTH - 1, "1\n}"));
}

#[test]
fn patterns_and_branches_count_towards_the_depth_limit() {
	let count = MAXIMUM_DEPTH + 1;
	assert_refused(&chain(
		"let x = when 0 is { ",
		"0 => 1, ",
		count,
		"else => 2 }",
	));
	assert_refused(&chain(
		"let x = when 0 is { ",
		"0 | ",
		count,
		"1 => 1, else => 2 }",
	));
}

/// Each `?.` nests deeper than the one before it, through types that nest as deep: the chain
/// grows until it is refused, and never overflows the stack.
#[test]
fn a_chain_of_safe_accesses_fits_the_test_thread() {
	let mut deepest = 0;
	for count in 1..=MAXIMUM_DEPTH {
		let mut source = String::new();
		for position in 0..count {
			let next = position + 1;
			source.push_str(&format!("type T{position} = {{ next: T{next}? }}\n"));
		}
		source.push_str(&format!(
			"type T{count} = {{ value: Integer }}\nlet first: T0? = none\nconsole.log(first{}?.value)\n",
			"?.next".repeat(count)
		));
		if checked(&source).program.is_none() {
			break;
		}
		deepest = count;
	}
	assert!(deepest >= 30, "{deepest}");
}

#[test]
fn nested_matches_fit_the_test_thread() {
	for (open, close) in [
		("when flag is { true => 1, false => ", " }"),
		("when true is { true => ", " }"),
		("when 1 is { (", ").. => 1, else => 2 }"),
		("when 1 is { 0..(", ") => 1, else => 2 }"),
		("when number is { 0..(", ") => 1, else => 2 }"),
		("when 1 is { 0 | (", ").. => 1, else => 2 }"),
		("when flag is { true => ", ", else => 2 }"),
	] {
		let mut deepest = 0;
		for count in 1..=MAXIMUM_DEPTH {
			let source = format!(
				"let flag = true\nlet number: Integer? = none\nlet result = {}2{}\n",
				open.repeat(count),
				close.repeat(count)
			);
			let tree = fa_parser::parse(&source);
			if tree.has_errors() || check(&tree, Target::Bun).program.is_none() {
				break;
			}
			deepest = count;
		}
		assert!(deepest >= 30, "{open}: {deepest}");
	}
}

#[test]
fn the_depth_of_a_default_counts_at_the_literal() {
	assert_refused(&chain(
		"type Box = { value = 1 + 2 + 3 }\nlet result = ",
		"1 + ",
		MAXIMUM_DEPTH - 3,
		"Box {}.value",
	));
}

#[test]
fn a_default_cannot_double_its_expansion_at_each_step() {
	let mut source = String::from("type T0 = { value = 0 }\n");
	for position in 1..=12 {
		let previous = position - 1;
		source.push_str(&format!(
			"type T{position} = {{ left = T{previous} {{}}, right = T{previous} {{}} }}\n"
		));
	}
	assert_refused(&source);
}

#[test]
fn a_chain_of_signatures_needed_by_defaults_is_bounded() {
	let mut source = String::new();
	for position in 0..MAXIMUM_DEPTH {
		source.push_str(&format!(
			"function f{position} = (x: {{ a = f{}({{}}) }}): Integer => x.a\n",
			position + 1
		));
	}
	source.push_str(&format!(
		"function f{MAXIMUM_DEPTH} = (_x: {{}}): Integer => 1\n"
	));
	assert_refused(&source);
}

#[test]
fn nested_array_literals_fit_the_test_thread() {
	let source = format!("let nested = {}1{}\n", "[".repeat(100), "]".repeat(100));
	assert_accepted(&source);
}

#[test]
fn nested_handlers_fit_the_test_thread() {
	let start = "type E = Errors { Bad }\nfunction load = (): Integer throws E => throw E.Bad\nlet value = ";
	assert_accepted(&chain(start, "load() catch error => ", 60, "0"));
	let left = format!(
		"{start}{}load(){} catch error => 0\n",
		"(".repeat(100),
		" catch error => throw error)".repeat(100)
	);
	assert_accepted(&left);
}

#[test]
fn constant_expressions_share_the_depth_limit() {
	for (head, tail) in [
		("let x: Integer where self <= ", "1 = 0"),
		("let y: InlineArray<Integer, ", "1> = []"),
		("let pair = (1, 2)\nlet z = pair[", "1]"),
	] {
		assert_accepted(&chain(head, "0 + ", MAXIMUM_DEPTH - 8, tail));
		assert_refused(&chain(head, "0 + ", MAXIMUM_DEPTH, tail));
	}
	assert_refused(&chain(
		"let p = (1, 2)\nconsole.log(",
		"1 + ",
		MAXIMUM_DEPTH - 3,
		"p[0 + 1])",
	));
}

#[test]
fn recursion_with_an_ever_larger_type_counts_towards_the_limit() {
	assert_refused(
		"function grow = <T>(value: T): Integer => grow([value])\nconsole.log(grow(1))\n",
	);
	assert_refused(
		"type Cell<T> = { value: T, function grow = (self): Integer => Cell { value = [self.value] }.grow() }\nconsole.log(Cell { value = 0 }.grow())\n",
	);
}
