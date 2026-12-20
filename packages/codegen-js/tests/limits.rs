use std::fmt::Write;
use std::fs;
use std::path::Path;

use fa_codegen_js::{Style, generate};
use fa_conformance::run_with_bun;

fn check(name: &str, body: &str, output: &str, errors: &str) -> String {
	let source = format!("file \"main.fa\"\nentry main\nfunction main(): Void {{\n{body}\n}}\n");
	let program = fa_ir::parse(&source).unwrap();
	fa_ir::validate(&program).unwrap();
	let run = |style, suffix: &str| {
		let javascript = generate(&program, style).unwrap();
		let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.{suffix}.mjs"));
		fs::write(&file, &javascript).unwrap();
		let result = run_with_bun(&file);
		assert_eq!(result.exit, Some(0), "{suffix}: {}", result.standard_error);
		assert_eq!(result.standard_output, output, "{suffix}");
		assert_eq!(result.standard_error, errors, "{suffix}");
		javascript
	};
	run(Style::Direct, "direct");
	run(Style::Presented, "presented")
}

#[test]
fn both_consoles_keep_the_last_of_256_arguments() {
	let arguments = "0, ".repeat(255) + "7";
	let body = format!("call console.log({arguments})\ncall console.error({arguments})");
	let line = "0 ".repeat(255) + "7\n";
	let javascript = check("wide", &body, &line, &line);
	let text = line.trim_end();
	assert_eq!(
		javascript,
		format!("console.log(\"{text}\");\nconsole.error(\"{text}\");\n")
	);
}

#[test]
fn strings_and_templates_preserve_every_byte_on_standard_error() {
	let body = r#"local i: Int53 = 5
call console.error("\01 false")
local %0: String = to_text(i)
local %1: String = concatenate("`${x}\\\u{2028}\u{2029}\u{1}\01", %0)
call console.error(%1, true)"#;
	let javascript = check(
		"escapes",
		body,
		"",
		"\x001 false\n`${x}\\\u{2028}\u{2029}\x01\x0015 true\n",
	);
	assert!(javascript.contains("console.error(`"));
}

const STEPS: usize = 6144;

#[test]
fn a_long_chain_of_checked_additions_folds_in_bounded_groups() {
	for integer in ["Int53", "Int16"] {
		let mut body = format!("local %0: {integer} = 0\n");
		for i in 0..STEPS {
			writeln!(
				body,
				"local %{}: {integer} = add(%{i}, 1) or stop \"{integer}\" at 1:1",
				i + 1
			)
			.unwrap();
		}
		writeln!(body, "call console.log(%{STEPS})").unwrap();
		let javascript = check(integer, &body, &format!("{STEPS}\n"), "");
		assert_eq!(javascript.matches("const $").count(), STEPS / 128);
	}
}

#[test]
fn a_long_chain_of_concatenations_becomes_several_templates() {
	let mut body = String::from("local start: String = \"start\"\nlocal %0: String = start\n");
	for i in 0..STEPS {
		writeln!(body, "local %{}: String = concatenate(%{i}, \".\")", i + 1).unwrap();
	}
	writeln!(body, "call console.log(%{STEPS})").unwrap();
	let javascript = check(
		"concatenate",
		&body,
		&format!("start{}\n", ".".repeat(STEPS)),
		"",
	);
	assert!(javascript.matches("`${").count() > 1);
}

#[test]
fn repeated_merges_stop_before_the_expression_gets_too_deep() {
	let body = format!(
		"local %0: Boolean = true\n{}call console.log(%0)",
		"if %0 { %0 = true }\n".repeat(129)
	);
	let javascript = check("logical", &body, "true\n", "");
	assert_eq!(javascript.matches(" && ").count(), 128);
	assert!(javascript.contains("if ($0)"));
}

#[test]
fn a_full_depth_test_stays_out_of_a_conditional_and_a_negated_loop_guard() {
	let mut test = String::from("local %0: Boolean = true\n");
	for i in 0..128 {
		writeln!(test, "local %{}: Boolean = equal(%{i}, true)", i + 1).unwrap();
	}
	let body = format!(
		"local result: Int53\n{test}if %128 {{ result = 1 }} else {{ result = 2 }}\ncall console.log(result)"
	);
	let javascript = check("conditional", &body, "1\n", "");
	assert!(javascript.contains("if ("));
	let body = format!("loop @0 {{\n{test}if %128 {{ break @0 }}\nbreak @0\n}}");
	let javascript = check("loop", &body, "", "");
	assert!(javascript.contains("while (true)"));
	assert!(javascript.contains("if ("));
}
