//! Every case file under `tests/cases` and every conformance program announces its
//! diagnostics in trailing comments (`-- error: CODE`, `-- warning: CODE`). The checker must
//! report exactly those, on those lines, and give a checked program when the case announces no
//! error.

use std::fs;
use std::path::Path;

use fa_checker::{Severity, Target, check_file};
use fa_parser::{Diagnostic, TypedSyntaxTree};

/// The line, the severity and the code of a diagnostic.
type Found = (usize, Severity, String);

fn summary(tree: &TypedSyntaxTree, diagnostic: &Diagnostic) -> Found {
	let line = tree
		.source_map
		.line_col(diagnostic.span.start)
		.map_or(0, |(line, _)| line + 1);
	let code = diagnostic.code.unwrap_or("syntax").to_string();
	(line, diagnostic.severity, code)
}

/// The differences between what a case announces and what the parser and the checker report,
/// or nothing when they agree.
fn differences(path: &Path) -> Vec<String> {
	let source = match fs::read_to_string(path) {
		Ok(source) => source,
		Err(error) => return vec![error.to_string()],
	};
	let tree = fa_parser::parse(&source);
	let expectations = match fa_conformance::expectations(&tree) {
		Ok(expectations) => expectations,
		Err(error) => return vec![error],
	};
	let checked = check_file(&tree, Target::JavaScript, &path.to_string_lossy());
	let reported: Vec<&Diagnostic> = tree
		.diagnostics
		.iter()
		.chain(&checked.diagnostics)
		.collect();
	let mut missing: Vec<Found> = expectations
		.diagnostics
		.iter()
		.map(|expected| (expected.line, expected.severity, expected.code.clone()))
		.collect();
	let announces_error = missing
		.iter()
		.any(|(_, severity, _)| *severity == Severity::Error);
	let mut lines = Vec::new();
	for diagnostic in reported {
		let found = summary(&tree, diagnostic);
		match missing.iter().position(|expected| *expected == found) {
			Some(position) => {
				missing.remove(position);
			}
			None => lines.push(format!(
				"line {}: found {:?} {}, not announced: {}",
				found.0, found.1, found.2, diagnostic.message
			)),
		}
	}
	for (line, severity, code) in missing {
		lines.push(format!(
			"line {line}: expected {severity:?} {code}, not reported"
		));
	}
	if lines.is_empty() && !announces_error && checked.program.is_none() {
		lines.push("no error announced, but no checked program".to_string());
	}
	lines
}

fn assert_folder_reports_what_it_announces(folder: &Path) {
	let cases = fa_conformance::programs(folder);
	assert!(!cases.is_empty(), "no case file under {}", folder.display());
	let mut failures = Vec::new();
	for case in &cases {
		let lines = differences(case);
		if !lines.is_empty() {
			let name = case.strip_prefix(folder).unwrap_or(case).display();
			failures.push(format!("{name}\n  {}", lines.join("\n  ")));
		}
	}
	assert!(
		failures.is_empty(),
		"{} of {} cases differ:\n\n{}",
		failures.len(),
		cases.len(),
		failures.join("\n\n")
	);
}

#[test]
fn every_case_reports_exactly_the_diagnostics_it_announces() {
	assert_folder_reports_what_it_announces(Path::new("tests/cases"));
}

#[test]
fn every_conformance_program_reports_exactly_the_diagnostics_it_announces() {
	for level in fa_conformance::levels() {
		assert_folder_reports_what_it_announces(&level);
	}
}
