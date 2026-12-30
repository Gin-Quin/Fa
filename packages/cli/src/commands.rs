//! Each command: it reads its files, calls the driver or the formatter, and writes the results.

mod executable;
mod sources;
mod testing;

use std::fs;
use std::io;
use std::path::Path;

use fa_driver::{InternalError, Program, Session, SourceMap, Target, render_diagnostics};

use crate::arguments::{Command, HELP, Selection};
use executable::Executable;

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
	// The entries of one command share the check of their modules.
	let session = &mut Session::default();
	match command {
		Command::Nothing => {
			eprint!("{HELP}");
			return Ok(1);
		}
		Command::Help => print!("{HELP}"),
		Command::Version => println!("fa {}", env!("CARGO_PKG_VERSION")),
		Command::Check { selection, target } => sources::check(session, selection, target)?,
		Command::Run {
			selection,
			arguments,
			settings,
		} => {
			let program = sources::runnable(session, selection, settings)?;
			return Executable::new(session, &program, settings.target, "run")?.run(&arguments);
		}
		Command::Test { files, settings } => return testing::run(session, files, false, settings),
		Command::Build {
			selection,
			output,
			settings,
		} => sources::build(session, selection, output.as_deref(), settings)?,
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
		Command::Intermediate { file, settings } => {
			print!(
				"{}",
				sources::runnable(session, Selection::File(file), settings)?
			);
		}
		Command::Llvm { file, settings } => {
			let program = sources::runnable(session, Selection::File(file), settings)?;
			let text = fa_driver::llvm(&program)
				.map_err(|refusal| InternalError::new(refusal.to_string()))?;
			print!("{text}");
		}
		Command::Interpret { file, settings, .. } if fa_driver::is_test_file(&file) => {
			return testing::run(session, vec![file], true, settings);
		}
		Command::Interpret {
			file,
			arguments,
			settings,
		} => {
			if settings.target == Target::Web {
				let message = "the interpreter has no page: use another target";
				return Err(Failure::Message(message.to_owned()));
			}
			let program = sources::runnable(session, Selection::File(file), settings)?;
			interpretable(&program)?;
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

/// The interpreter only runs code in Fa.
fn interpretable(program: &Program) -> Result<(), Failure> {
	if program.is_whole() {
		return Ok(());
	}
	let message = "the interpreter can't call C, nor reach the files, the network and the clock: use `fa run`";
	Err(Failure::Message(message.to_owned()))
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
