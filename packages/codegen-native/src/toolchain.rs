//! From LLVM IR to an executable: `llc` or `opt`, then the linker.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fmt::{self, Display, Formatter};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, io};

use fa_ir::{Libraries, Program};
use fa_parallel::in_parallel;

use crate::coroutines::COROUTINE;
use crate::unsupported::Unsupported;
use crate::{Overview, units, write};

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

const LINKER: &str = "cc";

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
	/// Compiles the units of a program at the same time and links them.
	pub fn build(
		&mut self,
		program: &Program,
		options: Options,
		executable: &Path,
	) -> Result<(), Failure> {
		let overview = Overview::of(program);
		let text = |files| write(program, Some(files), &overview).map_err(Failure::Unsupported);
		let libraries = &program.libraries;
		let linked = self.link(
			units(program, options.optimize),
			text,
			options,
			libraries,
			executable,
		);
		linked.map_err(|failure| match failure {
			Failure::Tool { name, message } if name == LINKER && program.calls_c() => {
				Failure::Missing(format!(
					"The libraries of C can't be linked. Name each one in `build.link` of `package.fa`, and its folder in `build.libraryPaths`:\n{}",
					message.trim_end()
				))
			}
			failure => failure,
		})
	}

	/// Compiles the units of a program and links them with the runtime, in this order. `text`
	/// gives the LLVM IR of a unit when it is needed: together, they can take a lot of memory.
	pub fn link<Unit: Send>(
		&mut self,
		units: Vec<Unit>,
		text: impl Fn(Unit) -> Result<String, Failure> + Sync,
		options: Options,
		libraries: &Libraries,
		executable: &Path,
	) -> Result<(), Failure> {
		let folder = tempfile::tempdir()?;
		let tools = llvm_tools();
		let object = |identity| folder.path().join(object_of(identity));
		let objects = in_parallel(units, |unit| {
			let unit = &text(unit)?;
			let identity = identity(unit, options);
			let path = object(identity);
			let known = self.objects.get(&identity);
			match known {
				Some(object) => fs::write(&path, &object.bytes)?,
				None => compile(unit, options, &tools, &path)?,
			}
			Ok((identity, known.is_some()))
		});
		let objects = objects.into_iter().collect::<Result<Vec<_>, Failure>>()?;
		self.links += 1;
		self.compiled = 0;
		for &(identity, is_known) in &objects {
			if !is_known {
				self.compiled += 1;
				let object = Object {
					bytes: fs::read(object(identity))?,
					used: 0,
				};
				self.objects.insert(identity, object);
			}
			if let Some(object) = self.objects.get_mut(&identity) {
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
		// The names of the objects change some choices of the linker. It runs in their folder, so
		// that the executable does not depend on where this folder is.
		let mut linker = Command::new(LINKER);
		linker.current_dir(folder.path());
		let lld = tools.join("gcc-ld");
		if lld.is_dir() {
			linker.arg(prefixed("-B", &lld)).arg("-fuse-ld=lld");
		} else if options.optimize {
			let advice =
				"An optimized native build needs `rust-lld`, which this Rust does not have";
			return Err(Failure::Missing(advice.into()));
		}
		if options.optimize {
			linker.args(["-s", "-Wl,--lto-O2,--thinlto-jobs=all"]);
		}
		linker
			.args(objects.iter().map(|&(identity, _)| object_of(identity)))
			.arg(runtime);
		for folder in &libraries.folders {
			linker.args([format!("-L{folder}"), format!("-Wl,-rpath,{folder}")]);
		}
		linker.args(libraries.names.iter().map(|name| format!("-l{name}")));
		run(linker
			.args(["-lm", "-Wl,--gc-sections", "-o"])
			.arg(std::path::absolute(executable)?))
	}
}

fn object_of(identity: u64) -> String {
	format!("{identity}.o")
}

/// Names what a unit and the options compile to, with FNV-1a: the same name in every build.
fn identity(unit: &str, options: Options) -> u64 {
	let start = match options.optimize {
		true => 1469598103934665603,
		false => 14695981039346656037,
	};
	(unit.bytes()).fold(start, |hash, byte| {
		(hash ^ u64::from(byte)).wrapping_mul(1099511628211)
	})
}

/// Compiles the text of a unit to an object. That of an optimized build holds LLVM bitcode with
/// a summary: the linker copies the small functions of a unit to those that call them, then
/// finishes the units at the same time.
fn compile(unit: &str, options: Options, tools: &Path, object: &Path) -> Result<(), Failure> {
	let text = object.with_extension("ll");
	// The target gives the alignments that the layouts rely on.
	let target = env!("FA_TARGET");
	fs::write(&text, format!("target triple = \"{target}\"\n{unit}"))?;
	let transform = |tool: &str, arguments: &str, input: &Path, output: &Path| {
		let mut tool = Command::new(tools.join(tool));
		if !options.checked {
			tool.arg("-disable-verify");
		}
		let arguments = arguments.split(' ');
		run(tool.args(arguments).arg("-o").args([output, input]))
	};
	if options.optimize {
		// The message of a stop goes to a function of its own: what remains of a small function that
		// checks its arguments is small enough for its callers.
		let arguments = "-passes=function(sroa),hotcoldsplit,thinlto-pre-link<O2> -thinlto-bc";
		return transform("opt", arguments, &text, object);
	}
	let arguments = "-O0 -filetype=obj -relocation-model=pic -function-sections";
	if !unit.contains(COROUTINE) {
		return transform("llc", arguments, &text, object);
	}
	// `llc` does not know coroutines.
	let split = object.with_extension("bc");
	let passes = "-passes=coro-early,cgscc(coro-split),coro-cleanup";
	transform("opt", passes, &text, &split)?;
	transform("llc", arguments, &split, object)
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
		io::ErrorKind::NotFound if name == LINKER => Failure::Missing(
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
