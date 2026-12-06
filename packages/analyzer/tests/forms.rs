//! The text dump of the forms (`design/resolved-forms.md` §5.2): every source of
//! `tests/forms/` beside its expected dump, written by hand from the
//! specification before the renderer.

use std::fs;
use std::path::Path;

use fa_analyzer::ids::NodeId;
use fa_analyzer::lower::{compare, dump, when};
use fa_analyzer::{Severity, analyze_source};

/// The dump of every `when` and comparison chain of `source`, in node order.
fn test_dump(source: &str) -> String {
	let (session, file) = analyze_source(source);
	let errors: Vec<_> = session
		.diagnostics(file)
		.iter()
		.filter(|diagnostic| diagnostic.severity == Severity::Error)
		.collect();
	assert!(errors.is_empty(), "{errors:#?}");
	let tree = session.tree(file);
	let analysis = session.analysis(file);
	let mut out = String::new();
	for node in (0..tree.nodes.len()).map(NodeId::new) {
		if let Ok(list) = when::decision_list(tree, analysis, session.types(), node) {
			dump::when(&mut out, session.types(), node, &list);
		}
		if let Some(form) = compare::form(tree, node) {
			dump::compare(&mut out, node, &form);
		}
	}
	out
}

#[test]
fn hand_written_dumps() {
	let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/forms");
	let mut sources: Vec<_> = fs::read_dir(&directory)
		.unwrap()
		.map(|entry| entry.unwrap().path())
		.filter(|path| path.extension().is_some_and(|extension| extension == "fa"))
		.collect();
	sources.sort();
	assert_eq!(sources.len(), 3, "{sources:?}");
	for source in sources {
		let expected = fs::read_to_string(source.with_extension("forms")).unwrap();
		let dumped = test_dump(&fs::read_to_string(&source).unwrap());
		assert_eq!(dumped, expected, "{}", source.display());
	}
}

/// A field added to a form must break the build until the dump prints it:
/// no pattern of the renderer elides a field with `..`.
#[test]
fn the_renderer_names_every_field() {
	let renderer = include_str!("../src/lower/dump.rs");
	for (line_number, line) in renderer.lines().enumerate() {
		let elided = line.match_indices("..").any(|(position, _)| {
			let after = line[position + 2..].trim_start();
			after.is_empty() || after.starts_with(['}', ')', ']', ','])
		});
		assert!(
			!elided,
			"dump.rs:{}: `..` in a pattern: {line}",
			line_number + 1
		);
	}
}
