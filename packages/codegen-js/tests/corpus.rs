//! The IR corpus shared by every engine: each program, generated in both styles and run with
//! Bun, does what its comments announce.

mod support;

use std::path::Path;

#[test]
fn every_program_of_the_ir_corpus_runs_as_it_announces_in_both_styles() {
	let folder = Path::new(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/../../conformance/ir/level-0"
	));
	let programs = support::programs(folder);
	assert!(
		!programs.is_empty(),
		"the IR corpus {} holds no program",
		folder.display()
	);
	let mut failures = Vec::new();
	for (path, text) in programs {
		if let Err(message) = support::run_in_both_styles(&path, &text) {
			failures.push(format!("{}: {message}", path.display()));
		}
	}
	assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
