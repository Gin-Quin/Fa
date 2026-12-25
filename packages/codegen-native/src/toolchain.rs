//! From LLVM IR to an executable: `opt`, `llc`, then the linker of the system.

use std::ffi::OsStr;
use std::fmt::{self, Display, Formatter};
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::{env, fs, io, thread};

use crate::unsupported::Unsupported;

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
	/// Optimize the program, as `fa build` does.
	pub optimize: bool,
	/// Report the blocks that the program never releases, and overwrite the released ones.
	pub checked: bool,
}

#[derive(Debug)]
pub enum Failure {
	Unsupported(Unsupported),
	/// A tool is missing: what the user can do about it.
	Missing(String),
	/// A tool refused its input: a bug of the generator.
	Tool {
		name: String,
		message: String,
	},
	Files(io::Error),
}

impl From<io::Error> for Failure {
	fn from(error: io::Error) -> Self {
		Self::Files(error)
	}
}

impl Display for Failure {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		match self {
			Self::Unsupported(unsupported) => unsupported.fmt(output),
			Self::Missing(advice) => output.write_str(advice),
			Self::Tool { name, message } => write!(output, "`{name}` failed:\n{message}"),
			Self::Files(error) => error.fmt(output),
		}
	}
}

static RUNTIME: &[u8] = include_bytes!(env!("FA_RUNTIME"));
static CHECKED_RUNTIME: &[u8] = include_bytes!(env!("FA_CHECKED_RUNTIME"));

/// Compiles the units of a program and links them with the runtime, in this order.
pub fn link(units: &[String], options: Options, executable: &Path) -> Result<(), Failure> {
	let folder = tempfile::tempdir()?;
	let tools = llvm_tools();
	let objects = compile_all(units, options, &tools, folder.path())?;
	let runtime = folder.path().join("runtime.a");
	fs::write(
		&runtime,
		if options.checked {
			CHECKED_RUNTIME
		} else {
			RUNTIME
		},
	)?;
	let mut linker = Command::new("cc");
	let lld = tools.join("gcc-ld");
	if lld.is_dir() {
		linker.arg(prefixed("-B", &lld)).arg("-fuse-ld=lld");
	}
	if options.optimize {
		linker.arg("-s");
	}
	run(linker
		.args(objects)
		.arg(runtime)
		.args(["-lm", "-Wl,--gc-sections", "-o"])
		.arg(executable))
}

/// Compiles units, as many at the same time as the machine has cores, and gives their objects.
fn compile_all(
	units: &[String],
	options: Options,
	tools: &Path,
	folder: &Path,
) -> Result<Vec<PathBuf>, Failure> {
	let next = AtomicUsize::new(0);
	let compile_next = || {
		let mut objects = Vec::new();
		while let index = next.fetch_add(1, Relaxed)
			&& let Some(unit) = units.get(index)
		{
			objects.push((index, compile(unit, index, options, tools, folder)?));
		}
		Ok(objects)
	};
	let cores = thread::available_parallelism().map_or(1, NonZero::get);
	let compiled: Result<Vec<_>, Failure> = thread::scope(|scope| {
		let threads: Vec<_> = (0..cores.min(units.len()))
			.map(|_| scope.spawn(compile_next))
			.collect();
		(threads.into_iter())
			.map(|thread| thread.join().expect("a compilation reports its failure"))
			.collect()
	});
	let mut objects: Vec<_> = compiled?.into_iter().flatten().collect();
	objects.sort();
	Ok(objects.into_iter().map(|(_, object)| object).collect())
}

/// Compiles the text of a unit.
fn compile(
	unit: &str,
	index: usize,
	options: Options,
	tools: &Path,
	folder: &Path,
) -> Result<PathBuf, Failure> {
	let [text, bitcode, object] =
		["ll", "bc", "o"].map(|extension| folder.join(format!("{index}.{extension}")));
	// The target gives the alignments that the layouts rely on.
	let target = env!("FA_TARGET");
	fs::write(&text, format!("target triple = \"{target}\"\n{unit}"))?;
	let mut input = &text;
	if options.optimize {
		// The program is complete, so only the runtime calls it from outside.
		run(Command::new(tools.join("opt"))
			.args([
				"-passes=internalize<preserve-gv=fa_entry>,default<O2>",
				"-o",
			])
			.args([&bitcode, input]))?;
		input = &bitcode;
	}
	run(Command::new(tools.join("llc"))
		.arg(if options.optimize { "-O2" } else { "-O0" })
		.args([
			"-filetype=obj",
			"-relocation-model=pic",
			"-function-sections",
			"-o",
		])
		.args([&object, input]))?;
	Ok(object)
}

fn prefixed(option: &str, path: &Path) -> std::ffi::OsString {
	let mut argument = std::ffi::OsString::from(option);
	argument.push(path);
	argument
}

/// The folder of `opt` and `llc`: that of an installed `fa`, else that of the `rustc` that
/// compiled this one.
fn llvm_tools() -> PathBuf {
	let bundled = env::current_exe().ok().and_then(|executable| {
		let folder = executable.canonicalize().ok()?.parent()?.join("../libexec");
		folder.join("llc").is_file().then_some(folder)
	});
	bundled.unwrap_or_else(|| env!("FA_LLVM_TOOLS").into())
}

fn run(command: &mut Command) -> Result<(), Failure> {
	let name = (Path::new(command.get_program()).file_name())
		.unwrap_or_else(|| OsStr::new("tool"))
		.to_string_lossy()
		.into_owned();
	let output = command.output().map_err(|error| match error.kind() {
		io::ErrorKind::NotFound if name == "cc" => Failure::Missing(
			"The native target needs a C compiler to link: `cc` is not found".into(),
		),
		io::ErrorKind::NotFound => Failure::Missing(format!(
			"The native target needs `{name}`. Install it with `rustup component add llvm-tools`"
		)),
		_ => Failure::Files(error),
	})?;
	if output.status.success() {
		return Ok(());
	}
	Err(Failure::Tool {
		name,
		message: String::from_utf8_lossy(&output.stderr).into_owned(),
	})
}
