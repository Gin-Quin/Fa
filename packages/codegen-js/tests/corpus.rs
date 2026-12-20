//! The IR corpus shared by every engine: each program, generated in both styles and run with
//! Bun, does what its comments announce.

mod support;

#[test]
fn every_program_of_the_ir_corpus_runs_as_it_announces_in_both_styles() {
	let mut failures = Vec::new();
	for folder in fa_conformance::ir_levels() {
		let programs = support::programs(&folder);
		assert!(!programs.is_empty(), "no programs in {}", folder.display());
		for (path, text) in programs {
			if let Err(message) = support::run_in_both_styles(&path, &text) {
				failures.push(format!("{}: {message}", path.display()));
			}
		}
	}
	assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
