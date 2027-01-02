//! The margin of a text of several lines (values/strings.md).

use super::helpers::assert_statement;
use crate::parse;

/// The code of each diagnostic, with its line, its column and the text it shows.
fn errors(source: &str) -> Vec<(&'static str, usize, usize, &str)> {
	let tree = parse(source);
	tree.diagnostics
		.iter()
		.map(|diagnostic| {
			let span = diagnostic.span;
			let (line, column) = tree.source_map.line_col(span.start).expect("a position");
			let code = diagnostic.code.unwrap_or("syntax");
			(code, line + 1, column + 1, &source[span.start..span.end])
		})
		.collect()
}

#[test]
fn a_closing_quote_alone_on_its_line_gives_the_margin() {
	assert_statement("\"\n\ta\n\t\tb\n\t\"", "\"a\\n\\tb\"");
	assert_statement("\"\n  a\n    b\n  \"", "\"a\\n  b\"");
	assert_statement("\"\n\ta\n\"", "\"\\ta\"");
	assert_statement("\" \t\n\ta\n\t\"", "\"a\"");
	// with Windows line endings
	assert_statement("\"\r\n\ta\r\n\r\n\tb\r\n\t\"", "\"a\\n\\nb\"");
}

#[test]
fn an_empty_line_before_the_closing_quote_ends_the_text_with_a_line_break() {
	assert_statement("\"\n\ta\n\n\t\"", "\"a\\n\"");
	assert_statement("\"\n\"", "\"\"");
	assert_statement("\"\n\n\t\"", "\"\"");
	assert_statement("\"\n\n\n\t\"", "\"\\n\"");
}

#[test]
fn a_line_of_spaces_and_tabs_can_be_shorter_than_the_margin() {
	assert_statement("\"\n\t\ta\n\t\n  \n\t\t\tb\n\t\t\"", "\"a\\n\\n\\n\\tb\"");
	assert_statement("\"\n\ta\n\t \n\tb\n\t\"", "\"a\\n \\nb\"");
}

#[test]
fn a_text_beside_one_of_its_quotes_has_no_margin() {
	assert_statement("\"a\n\tb\n\t\"", "\"a\\n\\tb\\n\\t\"");
	assert_statement("\"\n\ta\n\tb\"", "\"\\n\\ta\\n\\tb\"");
	assert_statement("\"\n\t{a\n\t}\"", "\"\\n\\t{a}\"");
	assert_statement("\"  \"", "\"  \"");
}

#[test]
fn an_escape_is_no_indentation() {
	assert_statement("\"\n\t\\ta\\n{b}\n\t\"", "\"\\ta\\n{b}\"");
	assert_eq!(
		errors("let a = \"\n\\tb\n\t\""),
		[("E-STR-14", 2, 1, "\\tb")]
	);
}

#[test]
fn the_code_of_an_interpolation_has_no_margin() {
	assert_statement("\"\n\t\t{a(\n1\n\t)} b\n\t\tc\n\t\t\"", "\"{a(1)} b\\nc\"");
	// a nested text follows the rule by itself
	assert_statement("\"\n\t{a + \"\n  b\n  \"}\n\t\"", "\"{(a + \"b\")}\"");
}

#[test]
fn a_line_without_the_whole_margin_is_reported() {
	assert_eq!(
		errors("let a = \"\n\t\tb\n\tc {d}\r\n\t\t\""),
		[("E-STR-14", 3, 2, "c {d}")]
	);
	// spaces do not stand for tabs
	assert_eq!(errors("let a = \"\n    b\n\t\""), [("E-STR-14", 2, 5, "b")]);
	assert_eq!(errors("let a = \"\n{b}\n\t\""), [("E-STR-14", 2, 1, "{b}")]);
	// only the first line
	assert_eq!(
		errors("let a = \"\nb\nc\n\t\"\nlet d = \"\n\te\nf\n\t\""),
		[("E-STR-14", 2, 1, "b"), ("E-STR-14", 7, 1, "f")]
	);
}

#[test]
fn a_text_that_is_never_closed_has_no_margin() {
	assert_eq!(errors("let a = \"\n"), [("E-LEX-6", 1, 9, "\"")]);
	assert_eq!(
		errors("let a = \"\n\tb {c(\"\n\""),
		[("E-STR-6", 2, 4, "{")]
	);
}
