use std::fs;
use std::path::Path;

use fa_conformance::{Expectations, expectations, levels, programs};

#[test]
fn every_program_parses_and_announces_an_expectation() {
	for folder in levels() {
		let paths = programs(&folder);
		assert!(!paths.is_empty(), "No Fa programs in {}", folder.display());

		for path in paths {
			let name = path.display();
			let expected = read_program(&path);
			assert!(
				expected != Expectations::default(),
				"{name}: no expectation"
			);
		}
	}
}

#[test]
fn module_expectations_belong_to_their_file_and_output_to_the_entry() {
	for folder in fa_conformance::module_programs() {
		let entry = folder.join("main.fa");
		assert!(entry.is_file(), "Missing {}", entry.display());
		let mut announced = false;
		for path in programs(&folder) {
			let name = path.display();
			let expected = read_program(&path);
			announced |= expected != Expectations::default();
			if path != entry {
				assert!(
					expected.prints.is_empty() && expected.stderr.is_empty() && expected.exit == 0,
					"{name}: announce output and exit status in main.fa"
				);
			}
		}
		assert!(announced, "{}: no expectation", folder.display());
	}
}

fn read_program(path: &Path) -> Expectations {
	let name = path.display();
	let source = fs::read_to_string(path).unwrap_or_else(|error| panic!("{name}: {error}"));
	let tree = fa_parser::parse(&source);
	assert!(
		tree.diagnostics.is_empty(),
		"{name}: {:#?}",
		tree.diagnostics
	);

	expectations(&tree).unwrap_or_else(|error| panic!("{name}: {error}"))
}
