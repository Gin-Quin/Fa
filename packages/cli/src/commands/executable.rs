//! What a target makes of a program: a JavaScript module for Bun, a page or a native executable, in
//! its place or in a private temporary file.

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use fa_driver::{InternalError, NativeFailure, Program, Session, Target};

use super::{Failure, write};

/// The name of the file that holds a program, after a name of its source.
pub fn file_name(name: &str, target: Target) -> String {
	match target {
		Target::Bun => format!("{name}.js"),
		Target::Web => format!("{name}.html"),
		Target::Native => format!("{name}{}", env::consts::EXE_SUFFIX),
	}
}

/// Writes the program that a target runs. A page also has a script, beside it.
pub fn emit(
	session: &mut Session,
	(name, program): (&str, &Program),
	target: Target,
	optimize: bool,
	path: &Path,
) -> Result<(), Failure> {
	match target {
		Target::Web => {
			let script = path.with_extension("js");
			write(&script, &fa_driver::page(program)?)?;
			let script = script.file_name().unwrap_or_default().to_string_lossy();
			write(path, &page(name, &script))
		}
		Target::Bun => write(path, &fa_driver::javascript(program)?),
		Target::Native => {
			let written = session.executable(program, optimize, path);
			written.map_err(|failure| match failure {
				NativeFailure::Tool { .. } | NativeFailure::Unsupported(_) => {
					Failure::Internal(InternalError::new(failure.to_string()))
				}
				_ => Failure::Message(failure.to_string()),
			})
		}
	}
}

/// A page that only holds what its script displays.
fn page(title: &str, script: &str) -> String {
	let written = |text: &str| {
		let text = text.replace('&', "&amp;").replace('<', "&lt;");
		text.replace('"', "&quot;")
	};
	let address = script.replace('%', "%25").replace('#', "%23");
	let address = address.replace('?', "%3F").replace('\\', "%5C");
	format!(
		"<!doctype html>
<html>
	<head>
		<meta charset=\"utf-8\">
		<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
		<title>{}</title>
		<script defer src=\"./{}\"></script>
	</head>
	<body></body>
</html>
",
		written(title),
		written(&address)
	)
}

/// A program compiled for `fa run` or for a file of `fa test`, removed at the end.
pub struct Executable {
	/// The runtime of the target, when the program needs one.
	bun: Option<PathBuf>,
	path: PathBuf,
}

impl Drop for Executable {
	fn drop(&mut self) {
		let _ = fs::remove_file(&self.path);
	}
}

impl Executable {
	pub fn new(
		session: &mut Session,
		program: &Program,
		target: Target,
		action: &str,
	) -> Result<Self, Failure> {
		let bun = match target {
			Target::Bun => Some(fa_driver::bun().ok_or_else(|| {
				Failure::Message(format!(
					"Bun is not found in PATH nor in ~/.bun/bin: `fa {action}` needs it"
				))
			})?),
			Target::Web => {
				return Err(Failure::Message(format!(
					"`fa {action}` can't open a page: write it with `fa build --target=web`"
				)));
			}
			Target::Native => None,
		};
		let time = SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.unwrap_or_default()
			.as_nanos();
		let name = format!("fa-{action}-{}-{time}", process::id());
		let path = env::temp_dir().join(file_name(&name, target));
		let executable = Self { bun, path };
		emit(session, (&name, program), target, false, &executable.path)?;
		Ok(executable)
	}

	fn command(&self) -> Command {
		match &self.bun {
			Some(bun) => {
				let mut command = Command::new(bun);
				command.arg(&self.path);
				command
			}
			None => Command::new(&self.path),
		}
	}

	pub fn run(&self, arguments: &[String]) -> Result<i32, Failure> {
		let status =
			(self.command().args(arguments).status()).map_err(|error| self.cannot_run(error))?;
		if status.code().is_none() {
			eprintln!("fa: the program crashed: {status}");
		}
		Ok(status.code().unwrap_or(1))
	}

	/// A fresh process per test. A timeout ends this file, like a runtime stop.
	pub fn test(&self, index: usize, timeout: Duration) -> Result<Option<i32>, Failure> {
		let start = Instant::now();
		let cannot_run = |error| self.cannot_run(error);
		let mut child = (self.command().arg(index.to_string()).spawn()).map_err(cannot_run)?;
		loop {
			if let Some(status) = child.try_wait().map_err(cannot_run)? {
				return Ok(Some(status.code().unwrap_or(101)));
			}
			let remaining = timeout.saturating_sub(start.elapsed());
			if remaining.is_zero() {
				child.kill().map_err(cannot_run)?;
				child.wait().map_err(cannot_run)?;
				return Ok(None);
			}
			thread::sleep(remaining.min(Duration::from_millis(5)));
		}
	}

	fn cannot_run(&self, error: io::Error) -> Failure {
		let name = self.bun.as_ref().map_or("the program", |_| "Bun");
		Failure::Message(format!("cannot run {name}: {error}"))
	}
}
