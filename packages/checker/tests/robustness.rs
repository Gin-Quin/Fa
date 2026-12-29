//! Even for legacy inputs, checking produces a program or reports an error.
//! Old expectations belong to their original harnesses.

use std::fs;
use std::panic;
use std::path::Path;

use fa_checker::{Target, check_file};
use fa_conformance::on_every_core;

#[test]
fn the_checker_handles_each_legacy_program_or_reports_an_error() {
	let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/legacy");
	let programs = fa_conformance::programs(&folder);
	assert!(
		!programs.is_empty(),
		"no program under {}",
		folder.display()
	);
	let failures: Vec<_> = on_every_core(&programs, |path| {
		fails(path).then(|| path.display().to_string())
	})
	.into_iter()
	.flatten()
	.collect();
	assert!(
		failures.is_empty(),
		"the checker failed on:\n{}",
		failures.join("\n")
	);
}

/// Whether the checker panics, or returns neither a program nor an error.
fn fails(path: &Path) -> bool {
	let source =
		fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
	let result = panic::catch_unwind(|| {
		let tree = fa_parser::parse(&source);
		let file = path.to_string_lossy();
		for target in [Target::Bun, Target::Native] {
			let checked = check_file(&tree, target, &file);
			let failed = tree.has_errors() || checked.diagnostics.iter().any(|d| d.is_error());
			// A check that asks for a value of the compiler has no result yet.
			let can_ask = source.contains('@') || source.contains("static ");
			let is_valid = checked.program.is_none() == failed || !failed && can_ask;
			assert!(is_valid, "{file} ({target:?})");
		}
	});
	result.is_err()
}
