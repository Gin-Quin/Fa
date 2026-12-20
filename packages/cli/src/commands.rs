//! Each command: it reads its files, calls the driver or the formatter, and writes the results.

use std::env;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::process;
use std::time::{SystemTime, UNIX_EPOCH};

use fa_driver::{Compilation, InternalError, SourceMap, Target, render_diagnostics};

use crate::arguments::{Command, HELP};

/// Why a command fails.
pub enum Failure {
	/// A message of the command itself: status 1.
	Message(String),
	/// What went wrong is written already, like diagnostics: status 1.
	Reported,
	/// A bug of the compiler: status 70.
	Internal(InternalError),
}

impl Failure {
	/// Writes the message of the failure and gives the exit status of the command.
	pub fn report(self) -> i32 {
		match self {
			Failure::Message(message) => {
				eprintln!("fa: {message}");
				1
			}
			Failure::Reported => 1,
			Failure::Internal(error) => {
				eprintln!("{error}");
				70
			}
		}
	}
}

impl From<InternalError> for Failure {
	fn from(error: InternalError) -> Self {
		Failure::Internal(error)
	}
}

/// Runs a command and gives its exit status.
pub fn run(command: Command) -> Result<i32, Failure> {
	match command {
		Command::Nothing => {
			eprint!("{HELP}");
			return Ok(1);
		}
		Command::Help => print!("{HELP}"),
		Command::Version => println!("fa {}", env!("CARGO_PKG_VERSION")),
		Command::Check(file) => {
			if compile(&file)?.has_errors() {
				return Err(Failure::Reported);
			}
		}
		Command::Run(file) => return run_with_bun(&file),
		Command::Build { file, output } => build(&file, output.as_deref())?,
		Command::Format { files, check } => {
			let mut status = 0;
			for file in files {
				if let Err(failure) = format(&file, check) {
					status = failure.report();
				}
			}
			return Ok(status);
		}
		Command::Intermediate(file) => {
			let compilation = compile(&file)?;
			print!("{}", compilation.program.ok_or(Failure::Reported)?);
		}
		Command::Interpret(file) => {
			let compilation = compile(&file)?;
			let program = compilation.program.ok_or(Failure::Reported)?;
			return Ok(fa_driver::interpret(
				&program,
				&mut io::stdout(),
				&mut io::stderr(),
			));
		}
	}
	Ok(0)
}

fn read(file: &str) -> Result<String, Failure> {
	fs::read_to_string(file)
		.map_err(|error| Failure::Message(format!("cannot read {file}: {error}")))
}

fn write(path: &Path, text: &str) -> Result<(), Failure> {
	fs::write(path, text)
		.map_err(|error| Failure::Message(format!("cannot write {}: {error}", path.display())))
}

/// Compiles a file for JavaScript and writes its diagnostics on standard error.
fn compile(file: &str) -> Result<Compilation, Failure> {
	let source = read(file)?;
	let compilation = fa_driver::compile(&source, file, Target::JavaScript)?;
	eprint!("{}", compilation.rendered_diagnostics());
	Ok(compilation)
}

/// The JavaScript module of a file, when it compiles without error.
fn javascript(file: &str) -> Result<String, Failure> {
	let program = compile(file)?.program.ok_or(Failure::Reported)?;
	Ok(fa_driver::javascript(&program)?)
}

/// `fa run`: the module goes in a temporary file that only this run uses.
fn run_with_bun(file: &str) -> Result<i32, Failure> {
	let module = javascript(file)?;
	let Some(bun) = fa_driver::bun() else {
		return Err(Failure::Message(
			"Bun is not found in PATH nor in ~/.bun/bin: `fa run` needs it".to_owned(),
		));
	};
	let time = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.unwrap_or_default()
		.as_nanos();
	let path = env::temp_dir().join(format!("fa-run-{}-{time}.js", process::id()));
	File::create_new(&path)
		.and_then(|mut temporary| temporary.write_all(module.as_bytes()))
		.map_err(|error| Failure::Message(format!("cannot write {}: {error}", path.display())))?;
	let status = process::Command::new(bun).arg(&path).status();
	let _ = fs::remove_file(&path);
	let status = status.map_err(|error| Failure::Message(format!("cannot run Bun: {error}")))?;
	// A program killed by a signal has no status.
	Ok(status.code().unwrap_or(1))
}

/// `fa build`: writes `<directory>/bun/<name>.js`.
fn build(file: &str, output: Option<&str>) -> Result<(), Failure> {
	let module = javascript(file)?;
	let source = Path::new(file);
	let directory = match output {
		Some(directory) => Path::new(directory).join("bun"),
		None => source.with_file_name("build").join("bun"),
	};
	fs::create_dir_all(&directory).map_err(|error| {
		Failure::Message(format!("cannot create {}: {error}", directory.display()))
	})?;
	let name = source.file_stem().unwrap_or_default().to_string_lossy();
	write(&directory.join(format!("{name}.js")), &module)
}

/// `fa format` for one file.
fn format(file: &str, check: bool) -> Result<(), Failure> {
	let source = read(file)?;
	let formatted = fa_formatter::format(&source).map_err(|diagnostics| {
		eprint!(
			"{}",
			render_diagnostics(&diagnostics, file, &SourceMap::new(&source))
		);
		Failure::Reported
	})?;
	if formatted == source {
		return Ok(());
	}
	if check {
		println!("{file}");
		return Err(Failure::Reported);
	}
	write(Path::new(file), &formatted)
}
