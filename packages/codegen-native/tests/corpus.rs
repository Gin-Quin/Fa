//! The IR corpus shared by every engine: each program, compiled with and without optimization,
//! does what its comments announce.
//!
//! `pending.txt` lists the programs that the generator still refuses. With `UPDATE_PENDING=1`,
//! the test writes the list instead: it only ever gets shorter.

mod support;

use std::collections::BTreeSet;
use std::path::Path;
use std::{env, fs};

use fa_codegen_native::Failure;

#[test]
fn every_program_of_the_ir_corpus_runs_as_it_announces() {
	let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pending.txt");
	let pending = fs::read_to_string(&file).unwrap();
	let pending: BTreeSet<_> = pending.lines().map(str::to_string).collect();
	let programs: Vec<_> = (fa_conformance::ir_levels().iter())
		.flat_map(|level| support::programs(level))
		.collect();
	let results = fa_conformance::on_every_core(&programs, |path| {
		support::check(&fs::read_to_string(path).unwrap())
	});

	let mut refused = BTreeSet::new();
	let mut failures = Vec::new();
	for (path, result) in programs.iter().zip(results) {
		let name: Vec<_> = path
			.iter()
			.rev()
			.take(2)
			.map(|part| part.to_string_lossy())
			.collect();
		let name = format!("{}/{}", name[1], name[0]);
		match result {
			Ok(()) => {}
			Err(Failure::Unsupported(reason)) => {
				if !pending.contains(&name) {
					failures.push(format!("{name}: {reason}"));
				}
				refused.insert(name);
			}
			Err(failure) => failures.push(format!("{name}: {failure}")),
		}
	}
	if env::var_os("UPDATE_PENDING").is_some_and(|value| value == "1") {
		let lines: String = refused.iter().map(|name| format!("{name}\n")).collect();
		fs::write(&file, lines).unwrap();
	} else {
		let working = pending.difference(&refused);
		failures.extend(working.map(|name| format!("{name}: runs, remove it from `pending.txt`")));
	}
	assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
