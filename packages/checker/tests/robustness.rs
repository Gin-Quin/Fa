//! Even for legacy inputs, checking produces a program or reports an error.
//! Old expectations belong to their original harnesses.

use std::fs;
use std::panic;
use std::path::{Path, PathBuf};
use std::thread;

use fa_checker::{Target, check_file};

#[test]
fn the_checker_handles_each_legacy_program_or_reports_an_error() {
	let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/legacy");
	let programs = fa_conformance::programs(&folder);
	assert!(
		!programs.is_empty(),
		"no program under {}",
		folder.display()
	);
	let workers = thread::available_parallelism().map_or(1, usize::from);
	let failures: Vec<String> = thread::scope(|scope| {
		let workers: Vec<_> = programs
			.chunks(programs.len().div_ceil(workers))
			.map(|programs| scope.spawn(|| failures(programs)))
			.collect();
		workers
			.into_iter()
			.flat_map(|worker| worker.join().expect("a worker reports its failures"))
			.collect()
	});
	assert!(
		failures.is_empty(),
		"the checker failed on:\n{}",
		failures.join("\n")
	);
}

/// The programs on which the checker panics, or returns neither a program
/// nor an error.
fn failures(programs: &[PathBuf]) -> Vec<String> {
	let mut failures = Vec::new();
	for path in programs {
		let source =
			fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
		let result = panic::catch_unwind(|| {
			let tree = fa_parser::parse(&source);
			let file = path.to_string_lossy();
			for target in [Target::JavaScript, Target::Native] {
				let checked = check_file(&tree, target, &file);
				let failed = tree.has_errors() || checked.diagnostics.iter().any(|d| d.is_error());
				assert_eq!(checked.program.is_none(), failed, "{file} ({target:?})");
			}
		});
		if result.is_err() {
			failures.push(path.display().to_string());
		}
	}
	failures
}
