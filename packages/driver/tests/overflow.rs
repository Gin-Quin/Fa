//! Compile the same source with both policies and exercise both execution engines.

use std::process::Command;

use fa_codegen_js::Style;
use fa_driver::{Target, bun, compile_with_overflow_checks, interpret};

fn run(source: &str, target: Target, checks: bool, status: i32, stdout: &str, stderr: &str) {
	let compiled = compile_with_overflow_checks(source, "main.fa", target, checks).unwrap();
	assert!(
		!compiled.has_errors(),
		"{}",
		compiled.rendered_diagnostics()
	);
	let program = compiled.program.unwrap();
	let mut output = Vec::new();
	let mut errors = Vec::new();
	let code = interpret(&program, &mut output, &mut errors);
	assert_eq!(
		(code, output.as_slice(), errors.as_slice()),
		(status, stdout.as_bytes(), stderr.as_bytes()),
		"{}",
		String::from_utf8_lossy(&errors)
	);
	if target == Target::JavaScript {
		for style in [Style::Direct, Style::Presented] {
			let javascript = fa_codegen_js::generate(&program, style).unwrap();
			let result = Command::new(bun().unwrap())
				.args(["-e", &javascript])
				.output()
				.unwrap();
			assert_eq!(
				String::from_utf8_lossy(&result.stderr),
				stderr,
				"{javascript}"
			);
			assert_eq!(result.status.code(), Some(status), "{javascript}");
			assert_eq!(
				String::from_utf8_lossy(&result.stdout),
				stdout,
				"{javascript}"
			);
		}
	}
}

#[test]
fn the_checker_rejects_certain_overflow_in_both_modes() {
	for target in [Target::JavaScript, Target::Native] {
		let source = "let x: Int8 = 127 + 1\nconsole.log(x)\n";
		let diagnostics = |checks| {
			let compiled = compile_with_overflow_checks(source, "main.fa", target, checks).unwrap();
			assert!(compiled.program.is_none());
			compiled.rendered_diagnostics()
		};
		assert_eq!(diagnostics(true), diagnostics(false));
	}
}

#[test]
fn release_wraps_full_widths_and_preserves_bounds_used_by_an_index_and_a_division() {
	let source = r#"function next = (n: Integer): Integer => n + 1
function step = (x: Integer): Integer<min = 1, max = 3> => x + 1
function square = (x: UInt128): UInt128 => x * x
let items = [1, 2, 3]
let p = step(3)
console.log(items[p - 1], 6 // p, p, square(UInt128.maxValue))
console.log(next(Integer.maxValue))
"#;
	run(
		source,
		Target::Native,
		false,
		0,
		"1 6 1 1\n-9223372036854775808\n",
		"",
	);
	run(
		source,
		Target::JavaScript,
		false,
		0,
		"1 6 1 1\n9007199254740992\n",
		"",
	);
}

#[test]
fn rounded_operands_keep_divisor_index_and_conversion_failures() {
	let source = r#"function next = (n: Integer): Integer => n + 1
let y = next(9007199254740991)
let z = next(y)
console.log(y, z, y == z, Int8(y) catch error => 3)
let d = y - z
console.log(5 // d catch error => 42)
let items = [1, 2, 3]
console.log(items[y] catch error => 23, items.get(y))
function difference = (x: Int64, y: Int64): Integer => x - y
console.log(difference(9007199254740993, 9007199254740992))
"#;
	run(
		source,
		Target::JavaScript,
		false,
		0,
		"9007199254740992 9007199254740992 true 3\n42\n23 none\n1\n",
		"",
	);
}

#[test]
fn a_rounded_operand_cannot_falsify_the_inferred_index() {
	let source = r#"function next = (n: Integer): Integer => n + 1
let y = next(9007199254740991)
if y >= 9007199254740991 {
	let i = y - 9007199254740991
	let values = [42]
	console.log(values[i])
}
"#;
	run(
		source,
		Target::JavaScript,
		false,
		101,
		"",
		"stop: Integer outside the proven range\n",
	);
}

#[test]
fn a_rounded_operand_cannot_enter_a_proven_singleton() {
	let source = r#"function next = (n: Integer): Integer => n + 1
let y = next(9007199254740991)
if y >= 9007199254740991 {
	let i: Integer<min = 9007199254740991> = y
	console.log(i)
}
"#;
	run(
		source,
		Target::JavaScript,
		false,
		101,
		"",
		"stop: Integer outside the proven range\n",
	);
}

#[test]
fn rounding_preserves_exponent_parity_and_keeps_nonfinite_values_out_of_integer_places() {
	let source = r#"function exponent = (x: Int128, n: UInt128): Integer => x ** n
console.log(exponent(-1, UInt128.maxValue))
function large = (x: Integer): Integer => x ** 10000
console.log(large(2))
"#;
	run(
		source,
		Target::JavaScript,
		false,
		101,
		"-1\n",
		"stop: Integer outside the proven range\n",
	);
}

#[test]
fn float_conversion_guards_use_the_target_bounds_in_every_mode() {
	let source = r#"function convert = (value: Float): Integer throws ArithmeticError => try Integer.truncate(value)
function output = (value: Float): String => "{convert(value)}" catch error => error.message
console.log(output(-9223372036854775808.0), output(9223372036854774784.0))
console.log(output(9223372036854775808.0), output(-9223372036854777856.0))
console.log(output(-9007199254740991.0), output(9007199254740992.0))
console.log(output(Float.nan), output(Float.infinity))
"#;
	let wide = "-9223372036854775808 9223372036854774784\n";
	let narrow =
		"-9223372036854776000 doesn't fit in Integer 9223372036854775000 doesn't fit in Integer\n";
	let outside =
		"9223372036854776000 doesn't fit in Integer -9223372036854778000 doesn't fit in Integer\n";
	let nonfinite = "NaN is not a finite number Infinity is not a finite number\n";
	for checks in [true, false] {
		run(
			source,
			Target::Native,
			checks,
			0,
			&format!("{wide}{outside}-9007199254740991 9007199254740992\n{nonfinite}"),
			"",
		);
		run(
			source,
			Target::JavaScript,
			checks,
			0,
			&format!(
				"{narrow}{outside}-9007199254740991 9007199254740992 doesn't fit in Integer\n{nonfinite}"
			),
			"",
		);
	}
}

#[test]
fn promoting_a_rounded_integer_cannot_reuse_a_stale_bound() {
	for conversion in ["Int64", "BigInt"] {
		let source = format!(
			r#"function next = (n: Integer): Integer => n + 1
let y = next(9007199254740991)
if y >= 9007199254740991 {{
	let widened = {conversion}(y)
	console.log(widened)
}}
"#
		);
		run(
			&source,
			Target::JavaScript,
			false,
			101,
			"",
			"stop: Integer outside the proven range\n",
		);
	}
}

#[test]
fn explicit_policies_do_not_depend_on_the_profile() {
	let source = r#"let v: UInt8 = 250
let widened: Integer = v.wrappingAdd(10)
console.log(widened, v.saturatingMul(2), v.checkedAdd(10) catch error => 0)
let n = UInt128.maxValue
console.log(n.wrappingMul(n), n.saturatingMul(n), n.checkedMul(n) catch error => 7)
let x: Int8 = -2
console.log(x.wrappingPow(n), x.saturatingPow(n), x.checkedPow(n) catch error => 12)
function exponent = (): Integer => -2
console.log(x.wrappingPow(exponent()) catch error => 13, x.checkedPow(exponent()) catch error => 14)
let two = 2
console.log(two.wrappingPow(64))
"#;
	for checks in [true, false] {
		for target in [Target::JavaScript, Target::Native] {
			run(
				source,
				target,
				checks,
				0,
				"4 255 0\n1 340282366920938463463374607431768211455 7\n0 -128 12\n13 14\n0\n",
				"",
			);
		}
	}
}

#[test]
fn an_explicit_integer_policy_observes_the_javascript_bound_after_64_bit_arithmetic() {
	for checks in [true, false] {
		for method in ["wrappingAdd", "saturatingAdd"] {
			let source = format!("let n = 9007199254740991\nconsole.log(n.{method}(1))\n");
			run(&source, Target::Native, checks, 0, "9007199254740992\n", "");
			run(
				&source,
				Target::JavaScript,
				checks,
				101,
				"",
				"stop: integer overflow: 9007199254740992 doesn't fit in Integer\n  at main.fa:2:13\n",
			);
		}
		for (method, result) in [
			("wrappingPow", "-9223372036854775808"),
			("saturatingPow", "9223372036854775807"),
		] {
			let source = format!("let n = 2\nconsole.log(n.{method}(63))\n");
			run(
				&source,
				Target::Native,
				checks,
				0,
				&format!("{result}\n"),
				"",
			);
			run(
				&source,
				Target::JavaScript,
				checks,
				101,
				"",
				&format!(
					"stop: integer overflow: {result} doesn't fit in Integer\n  at main.fa:2:13\n"
				),
			);
		}
		let source = "let n = 9007199254740991\nconsole.log(n.checkedAdd(1) catch error => 37)\n";
		run(source, Target::Native, checks, 0, "9007199254740992\n", "");
		run(source, Target::JavaScript, checks, 0, "37\n", "");
	}
}

#[test]
fn integer_parsing_checks_the_target_range_with_both_overflow_policies() {
	let source = r#"
function parse = (text: String): Integer => Integer.parse(text) catch _error => 0
console.log(parse("9007199254740992"), parse("-9223372036854775808"))
console.log(parse("9223372036854775807"), parse("9223372036854775808"))
"#;
	for checks in [true, false] {
		run(source, Target::JavaScript, checks, 0, "0 0\n0 0\n", "");
		run(
			source,
			Target::Native,
			checks,
			0,
			"9007199254740992 -9223372036854775808\n9223372036854775807 0\n",
			"",
		);
	}
}
