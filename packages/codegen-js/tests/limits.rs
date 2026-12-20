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

#[test]
fn comparing_a_wide_record_keeps_the_tree_shallow() {
	let fields = (0..1024)
		.map(|index| format!("x{index}: Int8"))
		.collect::<Vec<_>>()
		.join(", ");
	let values = vec!["0"; 1024].join(", ");
	let body = format!(
		"local first: {{ {fields} }} = record({values})
		local last: {{ {fields} }} = first
		last.x1023 = 1
		local %0: Boolean = equal(first, last)
		call console.log(%0)"
	);
	let javascript = check("wide-record", &body, "false\n", "");
	assert!(javascript.contains("console.log(first.x0 === last.x0 && "));
}

#[test]
fn record_text_can_grow_a_string_in_a_loop() {
	let body = r#"local item: { text: String } = record("x")
	loop @0 {
		item.text = to_text(item)
		break @0
	}
	call console.log(item.text)"#;
	let javascript = check("record-growth", body, "{ text = \"x\" }\n", "");
	assert!(javascript.contains("try {"));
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
		// The same depth bound with and without a handler around the entry.
		if integer == "Int16" {
			body.push_str("if false { call main() }\n");
		}
		let javascript = check(integer, &body, &format!("{STEPS}\n"), "");
		assert_eq!(javascript.contains("try {"), integer == "Int16");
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

#[test]
fn the_limit_helper_rethrows_other_errors_unchanged() {
	let mut javascript = check("rethrow", "if false { call main() }", "", "");
	javascript.push_str(
		r#"
for (const original of [new Error("Out of memory"), new RangeError("Out of memory!"), null]) {
	try {
		$limit(original);
	} catch (caught) {
		if (caught === original) continue;
	}
	throw new Error("lost the original error");
}
"#,
	);
	let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join("other-errors.mjs");
	fs::write(&file, javascript).unwrap();
	let result = run_with_bun(&file);
	assert_eq!(result.exit, Some(0), "{}", result.standard_error);
	assert!(result.standard_error.is_empty());
	assert!(result.standard_output.is_empty());
}

#[test]
fn writing_out_the_doublings_does_not_wrap_the_entry() {
	let body = "text = concatenate(text, text)\n".repeat(31);
	let source = format!(
		r#"file "main.fa"
entry main
function main(): Void {{
	local text: String = "x"
	{body}
}}
"#
	);
	let program = fa_ir::parse(&source).unwrap();
	fa_ir::validate(&program).unwrap();
	for style in [Style::Direct, Style::Presented] {
		let javascript = generate(&program, style).unwrap();
		assert!(!javascript.contains("try {"));
		assert!(!javascript.contains("$limit"));
	}
}

#[test]
fn a_long_call_chain_wraps_only_when_it_closes_a_cycle() {
	let mut source =
		String::from("file \"main.fa\"\nentry start\nfunction start(): Void { call step0() }\n");
	for index in 0..STEPS {
		writeln!(
			source,
			"function step{index}(): Void {{ call step{}() }}",
			index + 1
		)
		.unwrap();
	}
	for (last, wrapped) in [("", false), ("call step0()", true)] {
		let text = format!("{source}function step{STEPS}(): Void {{ {last} }}\n");
		let program = fa_ir::parse(&text).unwrap();
		fa_ir::validate(&program).unwrap();
		for style in [Style::Direct, Style::Presented] {
			let javascript = generate(&program, style).unwrap();
			assert_eq!(javascript.contains("try {"), wrapped);
			assert_eq!(javascript.contains("function $limit("), wrapped);
		}
	}
}
