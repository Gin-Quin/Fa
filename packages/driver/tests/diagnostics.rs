//! The chain of the stages on small sources: what stops it, and the text of the diagnostics.

use fa_driver::{
	Diagnostic, SourceMap, Target, compile, interpret, javascript, render_diagnostics,
};
use fa_parser::SourceSpan;

fn compiled(source: &str) -> fa_driver::Compilation {
	compile(source, "main.fa", Target::JavaScript).unwrap()
}

#[test]
fn a_diagnostic_is_one_line_with_its_place_and_its_code() {
	let compilation = compiled("let total: Integer = \"text\"\nconsole.log(total)\n");
	assert_eq!(
		compilation.rendered_diagnostics(),
		"main.fa:1:22: error[E-TYPE-1]: Expected an `Integer` here, but this is a `String`\n"
	);
	assert!(compilation.has_errors());
	assert!(compilation.program.is_none());
}

#[test]
fn the_diagnostics_follow_the_order_of_the_source() {
	let compilation = compiled("let x = 1\nlet y: Integer = true\nif x { }\n1 + 1\n");
	assert_eq!(
		compilation.rendered_diagnostics(),
		"main.fa:2:18: error[E-TYPE-1]: Expected an `Integer` here, but this is a `Boolean`\n\
		 main.fa:3:4: error[E-BOOL-1]: Expected a `Boolean`, found an `Integer`: nothing else is true or false, compare it instead, like `count > 0`\n\
		 main.fa:4:1: warning[W-DO-1]: This value is computed, then dropped: use it, or remove it\n"
	);
}

#[test]
fn a_file_with_a_syntax_error_is_not_checked() {
	let compilation = compiled("console.log(\"a\nlet x: Integer = true\n");
	assert_eq!(
		compilation.rendered_diagnostics(),
		"main.fa:1:12: error: This `(` is never closed: add a `)`\n\
		 main.fa:1:13: error[E-LEX-6]: This string is never closed: end it with `\"`\n"
	);
	assert!(compilation.program.is_none());
}

#[test]
fn a_warning_alone_still_gives_a_program() {
	let compilation = compiled("1 + 1\n");
	assert_eq!(
		compilation.rendered_diagnostics(),
		"main.fa:1:1: warning[W-DO-1]: This value is computed, then dropped: use it, or remove it\n"
	);
	assert!(!compilation.has_errors());
	assert!(compilation.program.is_some());
}

#[test]
fn a_related_place_is_written_under_its_diagnostic() {
	let source = "let total = 1\ntotal = 2\n";
	let mut diagnostic = Diagnostic::error("`total` can't change", SourceSpan::new(14, 19));
	diagnostic
		.related
		.push((SourceSpan::new(4, 9), "it is declared here".to_string()));
	assert_eq!(
		render_diagnostics(&[diagnostic], "folder/main.fa", &SourceMap::new(source)),
		"folder/main.fa:2:1: error: `total` can't change\n  folder/main.fa:1:5: it is declared here\n"
	);
}

#[test]
fn a_program_runs_on_the_interpreter_and_becomes_javascript() {
	let compilation = compiled("let name = \"Fa\"\nconsole.log(\"Hello {name}\")\n");
	let program = compilation.program.as_ref().unwrap();
	let mut output = Vec::new();
	let mut errors = Vec::new();
	assert_eq!(interpret(program, &mut output, &mut errors), 0);
	assert_eq!(String::from_utf8(output).unwrap(), "Hello Fa\n");
	assert!(errors.is_empty());
	assert_eq!(
		javascript(program).unwrap(),
		"const name = \"Fa\";\nconsole.log(`Hello ${name}`);\n"
	);
}

#[test]
fn a_stop_names_the_file_given_to_the_compilation() {
	let source =
		"mutable big = largest()\nbig += 1\nfunction largest = (): Integer => 9007199254740991\n";
	let compilation = compile(source, "examples/limit.fa", Target::JavaScript).unwrap();
	let mut output = Vec::new();
	let mut errors = Vec::new();
	let status = interpret(
		compilation.program.as_ref().unwrap(),
		&mut output,
		&mut errors,
	);
	assert_eq!(status, 101);
	assert_eq!(
		String::from_utf8(errors).unwrap(),
		"stop: integer overflow: 9007199254740992 doesn't fit in Integer\n  at examples/limit.fa:2:1\n"
	);
}

#[test]
fn the_javascript_of_a_program_compiled_for_native_code_is_an_internal_error() {
	let compilation = compile("let x = 1\nconsole.log(x)\n", "main.fa", Target::Native).unwrap();
	let error = javascript(compilation.program.as_ref().unwrap()).unwrap_err();
	assert_eq!(
		error.to_string(),
		"internal compiler error: the JavaScript generator refused the program: the local `x` of the function `%entry` has the type NativeInteger: JavaScript generation requires integers within Int53"
	);
}
