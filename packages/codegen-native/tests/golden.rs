//! Each program of `tests/programs/` beside the LLVM IR expected for it. With `UPDATE_GOLDEN=1`,
//! the test writes the generated text instead: read every changed file.

mod support;

use std::path::Path;
use std::{env, fs};

use fa_conformance::difference;

fn folder() -> &'static Path {
	Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/programs"))
}

#[test]
fn every_program_generates_exactly_the_text_beside_it() {
	let update = env::var_os("UPDATE_GOLDEN").is_some_and(|value| value == "1");
	let mut failures = Vec::new();
	for path in support::programs(folder()) {
		let program = support::parse(&fs::read_to_string(&path).unwrap());
		let generated = fa_codegen_native::generate(&program)
			.unwrap_or_else(|reason| panic!("{}: {reason}", path.display()));
		let golden = path.with_extension("ll");
		if update {
			fs::write(&golden, generated).unwrap();
			continue;
		}
		let expected = fs::read_to_string(&golden).unwrap_or_default();
		if generated != expected {
			let difference = difference(&expected, &generated);
			failures.push(format!(
				"{} (- expected, + generated):\n{difference}",
				golden.display()
			));
		}
	}
	assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

#[test]
fn every_program_runs_as_it_announces() {
	for path in support::programs(folder()) {
		let text = fs::read_to_string(&path).unwrap();
		support::check(&text).unwrap_or_else(|failure| panic!("{}: {failure}", path.display()));
	}
}
