//! Reading, compiling and running IR programs.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use fa_codegen_native::{Failure, Options, build};
use fa_conformance::{Run, expectations_of_lines};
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
		build(&program, options, &executable)?;
		let compared = (expectations_of_lines(text).unwrap()).compare(&run(&executable));
		compared.map_err(|difference| Failure::Tool {
			name: format!("{options:?}"),
			message: difference,
		})?;
	}
	Ok(())
}

/// Runs a program under a limit of time and of memory.
fn run(executable: &Path) -> Run {
	let script = "ulimit -v 4000000; exec timeout 60 \"$0\"";
	let arguments = [OsString::from("-c"), script.into(), executable.into()];
	let output = Command::new("bash").args(arguments).output().unwrap();
	Run {
		standard_output: String::from_utf8_lossy(&output.stdout).into_owned(),
		standard_error: String::from_utf8_lossy(&output.stderr).into_owned(),
		exit: output.status.code(),
	}
}
