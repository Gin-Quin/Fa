//! Each command: it reads its files, calls the driver or the formatter, and writes the results.

mod bun;
mod testing;

use std::fs;
use std::io;
use std::path::Path;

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
			if compile(&file, true)?.has_errors() {
				return Err(Failure::Reported);
			}
		}
		Command::Run {
			file,
			arguments,
			overflow_checks,
		} => return bun::Module::new(&javascript(&file, overflow_checks)?, "run")?.run(&arguments),
		Command::Test {
			files,
			overflow_checks,
		} => return testing::run(files, testing::Engine::Bun, overflow_checks),
		Command::Build {
			file,
			output,
			overflow_checks,
		} => build(&file, output.as_deref(), overflow_checks)?,
		Command::Format { files, check } => {
			let mut status = 0;
			for file in files {
				if let Err(failure) = format(&file, check) {
					status = failure.report();
				}
			}
			return Ok(status);
		}
		Command::Intermediate {
			file,
			overflow_checks,
		} => {
			let compilation = compile(&file, overflow_checks)?;
			print!("{}", compilation.program.ok_or(Failure::Reported)?);
		}
		Command::Interpret {
			file,
			overflow_checks,
			..
		} if fa_driver::is_test_file(&file) => {
			return testing::run(vec![file], testing::Engine::Interpreter, overflow_checks);
		}
		Command::Interpret {
			file,
			arguments,
			overflow_checks,
		} => {
			let compilation = compile(&file, overflow_checks)?;
			let program = compilation.program.ok_or(Failure::Reported)?;
			return Ok(fa_driver::interpret_with_arguments(
				&program,
				&arguments,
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
fn compile(file: &str, overflow_checks: bool) -> Result<Compilation, Failure> {
	let project = fa_driver::Project::standalone(Path::new(file))
		.map_err(|error| Failure::Message(format!("cannot read {file}: {error}")))?;
	let compilation = project.compile(Target::JavaScript, overflow_checks)?;
	eprint!("{}", compilation.rendered_diagnostics());
	Ok(compilation)
}

/// The JavaScript module of a file, when it compiles without error.
fn javascript(file: &str, overflow_checks: bool) -> Result<String, Failure> {
	let program = compile(file, overflow_checks)?
		.program
		.ok_or(Failure::Reported)?;
	Ok(fa_driver::javascript(&program)?)
}

/// `fa build`: writes `<directory>/bun/<name>.js`.
fn build(file: &str, output: Option<&str>, overflow_checks: bool) -> Result<(), Failure> {
	let module = javascript(file, overflow_checks)?;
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
