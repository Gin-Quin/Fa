use std::fs;
use std::path::Path;

use fa_conformance::{Expectations, expectations, programs};

#[test]
fn every_program_parses_and_announces_an_expectation() {
	let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/level-0");
	let paths = programs(&folder);
	assert!(!paths.is_empty(), "No Fa programs in {}", folder.display());

	for path in paths {
		let name = path.display();
		let source = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
		let tree = fa_parser::parse(&source);
		assert!(
			tree.diagnostics.is_empty(),
			"{name}: {:#?}",
			tree.diagnostics
		);

		let expected = expectations(&tree).unwrap_or_else(|error| panic!("{name}: {error}"));
		assert!(
			expected != Expectations::default(),
			"{name}: no expectation"
		);
	}
}
