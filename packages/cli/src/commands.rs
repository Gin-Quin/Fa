//! Each command: it reads its files, calls the driver or the formatter, and writes the results.

mod bun;
mod sources;
mod testing;

use std::fs;
use std::io;
use std::path::Path;

use fa_driver::{InternalError, SourceMap, render_diagnostics};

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
		Command::Check(selection) => sources::check(selection)?,
		Command::Run {
			selection,
			arguments,
			overflow_checks,
		} => {
			return bun::Module::new(&sources::runnable(selection, overflow_checks)?, "run")?
				.run(&arguments);
		}
		Command::Test {
			files,
			overflow_checks,
		} => return testing::run(files, testing::Engine::Bun, overflow_checks),
		Command::Build {
			selection,
			output,
			overflow_checks,
		} => sources::build(selection, output.as_deref(), overflow_checks)?,
		Command::Format { files, check } => {
			let files =
				fa_driver::format_sources(&sources::cwd()?, &files).map_err(Failure::Message)?;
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
			let compilation = sources::compile_file(&file, overflow_checks, true)?.0;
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
			let compilation = sources::compile_file(&file, overflow_checks, true)?.0;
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
