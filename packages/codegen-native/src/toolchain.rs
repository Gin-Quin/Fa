//! From LLVM IR to an executable: `opt`, `llc`, then the linker of the system.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fmt::{self, Display, Formatter};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::{env, fs, io, thread};

use fa_ir::Program;

use crate::unsupported::Unsupported;
use crate::{generate, generate_units};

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

/// For how many links an object that none of them uses is kept.
const RETAINED: usize = 8;

/// Makes executables, with the objects of the last ones: the same unit under the same options
/// is compiled once.
#[derive(Default)]
pub struct Linker {
	/// The objects by the identity of their unit.
	objects: HashMap<u64, Object>,
	links: usize,
	/// How many units the last link compiled.
	pub compiled: usize,
}

struct Object {
	bytes: Vec<u8>,
	/// The last link that used it.
	used: usize,
}

impl Linker {
	/// Compiles and links a program. A development build compiles its units at the same time,
	/// and LLVM optimizes a program as a whole.
	pub fn build(
		&mut self,
		program: &Program,
		options: Options,
		executable: &Path,
	) -> Result<(), Failure> {
		let units = if options.optimize {
			generate(program).map(|program| vec![program])
		} else {
			generate_units(program)
		};
		self.link(&units.map_err(Failure::Unsupported)?, options, executable)
	}

	/// Compiles the units of a program and links them with the runtime, in this order.
	pub fn link(
		&mut self,
		units: &[String],
		options: Options,
		executable: &Path,
	) -> Result<(), Failure> {
		let folder = tempfile::tempdir()?;
		let tools = llvm_tools();
		let objects = in_parallel(units, |index, unit| -> Result<_, Failure> {
			let path = folder.path().join(format!("{index}.o"));
			let identity = identity(unit, options);
			let known = self.objects.get(&identity);
			match known {
				Some(object) => fs::write(&path, &object.bytes)?,
				None => compile(unit, options, &tools, &path)?,
			}
			Ok((path, identity, known.is_some()))
		})?;
		self.links += 1;
		self.compiled = 0;
		for (path, identity, is_known) in &objects {
			if !is_known {
				self.compiled += 1;
				let object = Object {
					bytes: fs::read(path)?,
					used: 0,
				};
				self.objects.insert(*identity, object);
			}
			if let Some(object) = self.objects.get_mut(identity) {
				object.used = self.links;
			}
		}
		let oldest = self.links.saturating_sub(RETAINED);
		self.objects.retain(|_, object| object.used > oldest);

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
			.args(objects.iter().map(|(path, ..)| path))
			.arg(runtime)
			.args(["-lm", "-Wl,--gc-sections", "-o"])
			.arg(executable))
	}
}

/// Names what a unit and the options compile to.
fn identity(unit: &str, options: Options) -> u64 {
	let mut hasher = DefaultHasher::new();
	(unit, options.optimize).hash(&mut hasher);
	hasher.finish()
}

/// Does the same work for each input, on as many cores as the machine has, and gives the
/// results in their order.
pub fn in_parallel<I: Sync, O: Send, E: Send>(
	inputs: &[I],
	work: impl Fn(usize, &I) -> Result<O, E> + Sync,
) -> Result<Vec<O>, E> {
	let next = AtomicUsize::new(0);
	let work_on_next = || {
		let mut outputs = Vec::new();
		while let index = next.fetch_add(1, Relaxed)
			&& let Some(input) = inputs.get(index)
		{
			outputs.push((index, work(index, input)?));
		}
		Ok(outputs)
	};
	let cores = thread::available_parallelism().map_or(1, NonZero::get);
	let outputs: Result<Vec<_>, E> = thread::scope(|scope| {
		let threads: Vec<_> = (0..cores.min(inputs.len()))
			.map(|_| scope.spawn(work_on_next))
			.collect();
		(threads.into_iter())
			.map(|thread| thread.join().expect("the work reports its failure"))
			.collect()
	});
	let mut outputs: Vec<_> = outputs?.into_iter().flatten().collect();
	outputs.sort_by_key(|&(index, _)| index);
	Ok(outputs.into_iter().map(|(_, output)| output).collect())
}

/// Compiles the text of a unit to an object.
fn compile(unit: &str, options: Options, tools: &Path, object: &Path) -> Result<(), Failure> {
	let [text, bitcode] = ["ll", "bc"].map(|extension| object.with_extension(extension));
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
		.args([object, input]))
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
