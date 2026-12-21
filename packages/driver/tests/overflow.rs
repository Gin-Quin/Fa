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
