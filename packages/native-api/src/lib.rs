//! Types shared by the command driver and the native backend without linking LLVM.

pub mod artifact;
mod host;
pub mod options;

pub use artifact::{Artifact, CLibraryArtifacts, Timings};
pub use host::{bundled_tools, javascript_runtime};
pub use options::{CLibrary, Libraries, OptLevel, Options, Target};

/// How a program run in a child ended ([`LoadedProgram::run_in_child`]).
#[derive(Clone, Debug)]
pub struct ChildOutput {
	/// The exit code (128 + the signal when a signal ended it).
	pub code: i32,
	/// What it wrote on the standard error.
	pub stderr: Vec<u8>,
}

/// A program loaded in this process by the JIT (`jit.rs`): its `main`. A
/// trait object, so that the `fa` command, which only passes it on to
/// `fa-native`, references no code of LLVM and doesn't load `libLLVM`.
pub trait LoadedProgram: std::fmt::Debug {
	/// Runs `main` in this process, with the signals of a new program
	/// (`SIGPIPE` ends it, where the compiler ignores it). Returns its exit
	/// code, when `main` returns: a program that stops or exits ends the
	/// process itself.
	fn run(&self, name: &str, arguments: &[&std::ffi::OsStr]) -> i32;

	/// Runs `main` in a child of this process (a copy made by `fork`: the
	/// program is not compiled again), its standard input closed, and
	/// returns its exit code and what it wrote on the standard error.
	/// `None` when it didn't end before `timeout`, and was killed.
	fn run_in_child(
		&self,
		name: &str,
		arguments: &[&std::ffi::OsStr],
		timeout: std::time::Duration,
	) -> std::io::Result<Option<ChildOutput>>;
}

/// What package compilation gives besides the analysis' report.
#[derive(Debug)]
pub enum PackageOutcome<E> {
	/// The program, linked.
	Built(Artifact),
	/// The program, loaded in this process.
	Loaded(Box<dyn LoadedProgram>),
	/// The analysis found errors (in the report): nothing is linked.
	Errors,
	/// The program can't be compiled per unit (an asynchronous program, a
	/// construct the units don't compile yet): compile it as one module.
	Unsupported(String),
	/// The backend failed.
	Failed(E),
}
