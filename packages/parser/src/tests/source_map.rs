use crate::diagnostic::Diagnostic;
use crate::parsing::parse::parse;
use crate::source::{SourceMap, SourceSpan};

#[test]
fn source_map_line_starts() {
	let map = SourceMap::new("a\nb\nc");
	assert_eq!(map.line_starts, vec![0, 2, 4]);
}

#[test]
fn source_map_line_col() {
	let source = SourceMap::new("alpha\nbeta\ngamma");
	assert_eq!(source.line_col(0), Some((0, 0)));
	assert_eq!(source.line_col(3), Some((0, 3)));
	assert_eq!(source.line_col(6), Some((1, 0)));
	assert_eq!(source.line_col(10), Some((1, 4)));
}

#[test]
fn source_map_span_to_line_col() {
	let source = SourceMap::new("ab\ncd\nef");
	let span = SourceSpan::new(3, 5);
	assert_eq!(source.span_to_line_col(span), Some(((1, 0), (1, 2))));
}

#[test]
fn parsed_tree_has_a_source_map() {
	let tree = parse("a\n b\nc");
	assert_eq!(tree.source_map.line_starts, vec![0, 2, 5]);
}

#[test]
fn line_col_of_an_empty_source_and_of_its_end() {
	let map = SourceMap::new("");
	assert_eq!(map.line_col(0), Some((0, 0)));
	let map = SourceMap::new("ab\n");
	assert_eq!(map.line_col(3), Some((1, 0)));
}

#[test]
fn parsed_tree_slices_its_source() {
	let tree = parse("let a = 1\nlet b = 2");
	assert_eq!(tree.text(tree.root), "let a = 1\nlet b = 2");
	let crate::Node::Module { statements } = tree.at(tree.root) else {
		panic!("expected a module");
	};
	assert_eq!(tree.text(statements[1]), "let b = 2");
	assert_eq!(
		tree.source_map.span_to_line_col(tree.span(statements[1])),
		Some(((1, 0), (1, 9)))
	);
}

#[test]
fn warnings_are_not_errors() {
	let warning = Diagnostic::warning("Unused value", SourceSpan::new(4, 5));
	assert!(!warning.is_error());
	let map = SourceMap::new("let a = 1");
	assert_eq!(
		warning.display(&map).to_string(),
		"1:5: warning: Unused value"
	);
}

#[test]
fn related_information_is_kept() {
	let diagnostic = Diagnostic::error("Never closed", SourceSpan::new(0, 1))
		.with_related(SourceSpan::new(5, 6), "opened here");
	assert_eq!(
		diagnostic.related,
		vec![(SourceSpan::new(5, 6), "opened here".to_string())]
	);
}

#[test]
fn second_error_at_the_same_position_is_dropped() {
	// `1` is reported once, not again as an unexpected token after the statement
	let tree = parse("let 1 = 2");
	assert_eq!(tree.diagnostics.len(), 1);
}

#[test]
fn a_column_counts_characters_and_not_bytes() {
	let map = SourceMap::new("é = \"日本\" + x\nñ");
	// `x` follows three characters of two or three bytes each
	assert_eq!(map.line_col("é = \"日本\" + ".len()), Some((0, 11)));
	assert_eq!(map.line_col("é".len()), Some((0, 1)));
	// the next line starts again at zero
	assert_eq!(map.line_col("é = \"日本\" + x\nñ".len()), Some((1, 1)));
}

#[test]
fn files_have_independent_roots_and_locations() {
	let parsed = crate::parse_files(&[
		("first.fa", "let broken = ("),
		("empty.fa", ""),
		("next.fa", "-- é\nlet word = \"été\""),
	]);
	assert_eq!(parsed.roots.len(), 3);
	let tree = &parsed.tree;
	assert!(tree.has_errors());
	for diagnostic in &tree.diagnostics {
		assert_eq!(
			tree.source_map.file_position("", diagnostic.span.start).0,
			"first.fa"
		);
	}
	assert_eq!(tree.text(parsed.roots[1]), "");
	assert_eq!(tree.text(parsed.roots[2]), "let word = \"été\"");
	let offset = tree.span(parsed.roots[2]).end;
	assert_eq!(
		tree.source_map.file_position("", offset),
		("next.fa", 1, 16)
	);
}

#[test]
fn a_token_cannot_continue_into_the_next_file() {
	for broken in ["\"oops", "---unfinished", "1 +", "let"] {
		let files = crate::parse_files(&[("a.fa", broken), ("b.fa", "let x = 1")]);
		assert_eq!(files.tree.text(files.roots[1]), "let x = 1");
		assert_eq!(
			files.tree.source_map.file_position("", broken.len()),
			("a.fa", 0, broken.len())
		);
	}
}

#[test]
fn the_last_comment_of_a_file_stays_in_that_file() {
	let parsed = crate::parse_files(&[("a.fa", "-- end"), ("b.fa", "export = 2")]);
	assert_eq!(parsed.tree.documentation(parsed.roots[1]), None);
}
