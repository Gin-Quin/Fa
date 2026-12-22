//! A private temporary module per invocation of `fa run` or per file of `fa test`.

use std::env;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::{self, Command};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::Failure;

pub struct Module {
	bun: PathBuf,
	path: PathBuf,
}

impl Drop for Module {
	fn drop(&mut self) {
		let _ = fs::remove_file(&self.path);
	}
}

impl Module {
	pub fn new(javascript: &str, action: &str) -> Result<Self, Failure> {
		let bun = fa_driver::bun().ok_or_else(|| {
			Failure::Message(format!(
				"Bun is not found in PATH nor in ~/.bun/bin: `fa {action}` needs it"
			))
		})?;
		let time = SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.unwrap_or_default()
			.as_nanos();
		let path = env::temp_dir().join(format!("fa-{action}-{}-{time}.js", process::id()));
		let cannot_write =
			|error| Failure::Message(format!("cannot write {}: {error}", path.display()));
		let mut temporary = File::create_new(&path).map_err(cannot_write)?;
		let module = Module { bun, path };
		temporary
			.write_all(javascript.as_bytes())
			.map_err(|error| {
				Failure::Message(format!("cannot write {}: {error}", module.path.display()))
			})?;
		Ok(module)
	}

	fn command(&self) -> Command {
		let mut command = Command::new(&self.bun);
		command.arg(&self.path);
		command
	}

	pub fn run(&self, arguments: &[String]) -> Result<i32, Failure> {
		let status = self
			.command()
			.args(arguments)
			.status()
			.map_err(cannot_run)?;
		Ok(status.code().unwrap_or(1))
	}

	/// A fresh process per test. A timeout ends this file, like a runtime stop.
	pub fn test(&self, index: usize, timeout: Duration) -> Result<Option<i32>, Failure> {
		let start = Instant::now();
		let mut child = self
			.command()
			.arg(index.to_string())
			.spawn()
			.map_err(cannot_run)?;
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
}

fn cannot_run(error: io::Error) -> Failure {
	Failure::Message(format!("cannot run Bun: {error}"))
}
