//! The checker never panics: it checks every legacy program of the repository, whatever its
//! level and its errors. The results are not compared.

use std::fs;
use std::panic;
use std::path::Path;

use fa_checker::{Target, check_file};

#[test]
fn the_checker_never_panics_on_a_legacy_program() {
	let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/legacy");
	let programs = fa_conformance::programs(&folder);
	assert!(
		!programs.is_empty(),
		"no program under {}",
		folder.display()
	);
	let mut panicked = Vec::new();
	for path in &programs {
		let source = fs::read_to_string(path).unwrap_or_default();
		let result = panic::catch_unwind(|| {
			let tree = fa_parser::parse(&source);
			let file = path.to_string_lossy();
			check_file(&tree, Target::JavaScript, &file);
			check_file(&tree, Target::Native, &file);
		});
		if result.is_err() {
			panicked.push(path.display().to_string());
		}
	}
	assert!(
		panicked.is_empty(),
		"the checker panicked on:\n{}",
		panicked.join("\n")
	);
}
