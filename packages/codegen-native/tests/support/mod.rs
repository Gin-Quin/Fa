//! Reading, compiling and running IR programs.

use std::fs;
use std::path::{Path, PathBuf};

use fa_codegen_native::{Failure, Linker, Options};
use fa_conformance::{expectations_of_lines, run_executable};
use fa_ir::Program;

/// The IR programs of a folder, sorted.
pub fn programs(folder: &Path) -> Vec<PathBuf> {
	let entries = fs::read_dir(folder)
		.unwrap_or_else(|error| panic!("cannot read {}: {error}", folder.display()));
	let mut paths: Vec<_> = entries
		.map(|entry| entry.unwrap().path())
		.filter(|path| path.extension().is_some_and(|extension| extension == "ir"))
		.collect();
	assert!(!paths.is_empty(), "no program in {}", folder.display());
	paths.sort();
	paths
}

pub fn parse(text: &str) -> Program {
	let program = fa_ir::parse(text).unwrap_or_else(|error| panic!("does not parse: {error}"));
	fa_ir::validate(&program).unwrap_or_else(|errors| panic!("is not valid: {errors:?}"));
	program
}

/// What the program does otherwise than its comments announce, or why it does not compile. The
/// checked run finds the blocks that are never released, or read after their release.
pub fn check(text: &str) -> Result<(), Failure> {
	let program = parse(text);
	let folder = tempfile::tempdir().unwrap();
	for options in [
		Options {
			optimize: false,
			checked: true,
		},
		Options {
			optimize: true,
			checked: false,
		},
	] {
		let executable = folder.path().join("program");
		Linker::default().build(&program, options, &executable)?;
		let compared = (expectations_of_lines(text).unwrap()).compare(&run_executable(&executable));
		compared.map_err(|difference| Failure::Tool {
			name: format!("{options:?}"),
			message: difference,
		})?;
	}
	Ok(())
}
