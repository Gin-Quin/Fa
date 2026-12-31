//! Types limited by a condition, like `Integer where self >= 0`.

use super::helpers::{assert_error_message, assert_has_error, assert_module, assert_statement};

#[test]
fn a_refinement_extends_to_the_end_of_the_type() {
	assert_statement(
		"type Month = Integer where self is in 1..=12",
		"type Month = (Integer where (self is in (1..=12)))",
	);
	assert_statement(
		"type Outside = Integer where self < 0 or self > 9",
		"type Outside = (Integer where ((self < 0) or (self > 9)))",
	);
	assert_statement(
		"type Digits = Text | Integer where self is 0 | 1",
		"type Digits = ((Text | Integer) where (self is (0 | 1)))",
	);
	assert_module(
		"type Hour = Integer\n  where self is in 0..24\ntype Minute = Integer where self is in 0..60",
		"type Hour = (Integer where (self is in (0..24)));\ntype Minute = (Integer where (self is in (0..60)));",
	);
}

#[test]
fn a_refinement_inside_a_type_goes_in_parentheses() {
	assert_statement(
		"let age: (Integer where self >= 0)? = none",
		"let age: ((Integer where (self >= 0)))? = none",
	);
	assert_statement(
		"type Size = (Integer where self >= 0) | None",
		"type Size = (((Integer where (self >= 0))) | None)",
	);
	assert_statement(
		"type Pair = Tuple<Integer where self is 0 | 1, (Integer where self < 0)>",
		"type Pair = Tuple<(Integer where (self is (0 | 1))), ((Integer where (self < 0)))>",
	);
}

#[test]
fn annotations_take_a_refinement() {
	assert_statement(
		"let day: Integer where self is in 1..=31 = 4",
		"let day: (Integer where (self is in (1..=31))) = 4",
	);
	assert_statement(
		"function f = (n: Integer where self >= 0, m: Integer where self < 0 = -1) => n",
		"function f = (n: (Integer where (self >= 0)), m: (Integer where (self < 0)) = -1) => n",
	);
	assert_statement(
		"type Clock = { hour: Integer where self is in 0..24, minute: Integer where self is in 0..60 = 0 }",
		"type Clock = {\n\thour: (Integer where (self is in (0..24)))\n\tminute: (Integer where (self is in (0..60))) = 0\n}",
	);
}

#[test]
fn the_clauses_of_a_function_stay_its_own() {
	assert_statement(
		"function f = (n: Integer): Integer where n >= 0 => n",
		"function f = (n: Integer): Integer where (n >= 0) => n",
	);
	assert_statement(
		"function f = (): (Integer where self >= 0) => 0",
		"function f = (): ((Integer where (self >= 0))) => 0",
	);
	assert_statement(
		"function f = (n: Integer where self >= 0): (Integer where self < 9) where n < 9 ensures result == n => n",
		"function f = (n: (Integer where (self >= 0))): ((Integer where (self < 9))) where (n < 9) ensures (result == n) => n",
	);
	assert_statement(
		"type Read = (n: Integer) => Integer where n >= 0",
		"type Read = (n: Integer) => Integer where (n >= 0)",
	);
	assert_statement(
		"type Read = (n: Integer) => (Integer where self >= 0)",
		"type Read = (n: Integer) => ((Integer where (self >= 0)))",
	);
	assert_statement(
		"type Read = (Integer where self >= 0, String) => Integer",
		"type Read = ((Integer where (self >= 0)), String) => Integer",
	);
	assert_statement(
		"type Read = (get: (n: Integer where self > 0) => Integer) => Integer where valid(get)",
		"type Read = (get: (n: (Integer where (self > 0))) => Integer) => Integer where valid(get)",
	);
}

#[test]
fn a_comparison_inside_a_generic_list_goes_in_parentheses() {
	assert_statement(
		"let hours: Array<Integer where self is in 0..24> = []",
		"let hours: Array<(Integer where (self is in (0..24)))> = []",
	);
	for (source, printed) in [
		(
			"let sizes: Array<(Integer where self > 0)> = []",
			"let sizes: Array<((Integer where (self > 0)))> = []",
		),
		(
			"let sizes: Map<String, Integer where (self > 0)> = []",
			"let sizes: Map<String, (Integer where ((self > 0)))> = []",
		),
	] {
		assert_statement(source, printed);
	}
	assert_error_message(
		"type Buffer<size: Integer where self >= 1> = { size: Integer }",
		"like `Array<(Integer where self > 0)>`",
	);
	for condition in [
		"self > 0",
		"self >= 0",
		"not self < 0",
		"self is in 0..9 and self > 2",
	] {
		assert_error_message(
			&format!("let sizes: Array<Integer where {condition}> = []"),
			"like `Array<(Integer where self > 0)>`",
		);
	}
}

#[test]
fn a_pattern_takes_a_refinement_in_parentheses() {
	assert_statement(
		"n is (Integer where self >= 0)",
		"(n is ((Integer where (self >= 0))))",
	);
	assert_statement(
		"when n is { (Integer where self >= 0) => 1, else => 0 }",
		"when n is {\n\t((Integer where (self >= 0))) => 1\n\telse => 0\n}",
	);
	assert_statement(
		"(Integer where self >= 0)(4)",
		"((Integer where (self >= 0)))(4)",
	);
}

#[test]
fn incomplete_refinements() {
	assert_has_error("type Month = Integer where");
	assert_has_error("type Month = where self > 0");
	assert_has_error("type Month = Integer where self > 0 where self < 13");
	assert_has_error("type Month = Integer ensures self > 0");
	assert_has_error("let n = 4 where self > 0");
}
