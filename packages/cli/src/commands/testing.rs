//! Run selected test files. All files are checked before selection because a focused test
//! in any one file changes which tests run in every file.

use std::env;
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use fa_driver::{Program, Session, TestMode};

use crate::arguments::Settings;

use super::executable::Executable;
use super::{Failure, sources};

const FILE_TIMEOUT_SECONDS: u64 = 300;

/// Runs the tests on the target, or on the interpreter.
pub fn run(
	session: &mut Session,
	mut files: Vec<String>,
	interpreted: bool,
	settings: Settings,
) -> Result<i32, Failure> {
	let mut suites = Vec::new();
	let mut focused = false;
	let mut errors = false;
	let mut checked = Vec::new();
	let package = files.first().filter(|file| !fa_driver::is_test_file(file));
	if files.is_empty() || package.is_some() {
		if let Some(packages) =
			sources::packages(package.map(String::as_str), Some(settings.target))?
		{
			for package in packages {
				for path in package.tests() {
					let file = package.directory.join(path);
					let file = file
						.strip_prefix(sources::cwd()?)
						.unwrap_or(&file)
						.to_string_lossy()
						.into_owned();
					let compiled =
						sources::compile_member(session, &package, path, settings, true)?;
					checked.push((file, compiled, package.config.timeout_ms));
				}
			}
			files.clear();
		} else if package.is_some() {
			return Err(Failure::Message(format!("no package named `{}`", files[0])));
		} else {
			files = discover()?;
		}
	}
	for file in files {
		let (compiled, timeout) = sources::compile_file(session, &file, settings, true)?;
		checked.push((file, compiled, timeout));
	}
	for (file, compiled, timeout) in checked {
		let Some(program) = compiled.program else {
			errors = true;
			continue;
		};
		if let Some(test) = program
			.tests
			.iter()
			.find(|test| test.mode == TestMode::Only)
		{
			focused = true;
			if let Some(reason) = refused_focus(&file) {
				eprintln!(
					"fa: {}: remove `only` before running tests {reason}",
					test.location.in_file(&file)
				);
				errors = true;
			}
		}
		suites.push((file, program, Duration::from_millis(timeout)));
	}
	if errors {
		return Err(Failure::Reported);
	}
	let timeout = file_timeout()?;
	let mut status = 0;
	for (file, program, test_timeout) in suites {
		if interpreted {
			super::interpretable(&program)?;
		}
		let selected = |mode| mode == TestMode::Only || (!focused && mode == TestMode::Run);
		let executable = (!interpreted && program.tests.iter().any(|test| selected(test.mode)))
			.then(|| Executable::new(session, &program, settings.target, "test"))
			.transpose()?;
		status |= run_file(&file, &program, executable, selected, timeout, test_timeout)?;
	}
	Ok(status)
}

fn discover() -> Result<Vec<String>, Failure> {
	let failure = |error| Failure::Message(format!("cannot list test files: {error}"));
	let mut files = Vec::new();
	for entry in fs::read_dir(".").map_err(failure)? {
		let entry = entry.map_err(failure)?;
		let file = entry.file_name().to_string_lossy().into_owned();
		if fa_driver::is_test_file(&file) && entry.path().is_file() {
			files.push(file);
		}
	}
	files.sort();
	Ok(files)
}

fn file_timeout() -> Result<Duration, Failure> {
	let seconds = match env::var("FA_TEST_TIMEOUT") {
		Err(env::VarError::NotPresent) => FILE_TIMEOUT_SECONDS,
		value => value
			.ok()
			.and_then(|value| value.parse::<u64>().ok())
			.filter(|&seconds| seconds > 0)
			.ok_or_else(|| {
				Failure::Message("FA_TEST_TIMEOUT must be a positive number of seconds".to_owned())
			})?,
	};
	Ok(Duration::from_secs(seconds))
}

fn refused_focus(file: &str) -> Option<&'static str> {
	if env::var_os("CI").is_some() {
		return Some("in CI");
	}
	let path = Path::new(file).canonicalize().ok()?;
	let folder = path.parent()?;
	let git = |arguments: &[&str]| {
		let output = Command::new("git")
			.current_dir(folder)
			.args(arguments)
			.output()
			.ok()?;
		output
			.status
			.success()
			.then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
	};
	// A detached HEAD, or no repository, has no current branch.
	let branch = git(&["symbolic-ref", "--quiet", "HEAD"])?;
	let default = git(&["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"])
		.and_then(|reference| {
			reference
				.strip_prefix("refs/remotes/origin/")
				.map(str::to_owned)
		})
		.or_else(|| git(&["config", "--get", "init.defaultBranch"]))
		.unwrap_or_else(|| "main".to_owned());
	(branch == format!("refs/heads/{default}")).then_some("on the default branch")
}

fn run_file(
	file: &str,
	program: &Program,
	executable: Option<Executable>,
	selected: impl Fn(TestMode) -> bool,
	timeout: Duration,
	test_timeout: Duration,
) -> Result<i32, Failure> {
	let started = Instant::now();
	let mut failed = false;
	let mut stopped = false;
	for (index, test) in program.tests.iter().enumerate() {
		let outcome = if !selected(test.mode) {
			"skip"
		} else if stopped {
			"not run"
		} else {
			let status = match &executable {
				Some(executable) => {
					run_test(executable, file, index, started, timeout, test_timeout)?
				}
				None => {
					fa_driver::interpret_test(program, index, &mut io::stdout(), &mut io::stderr())
				}
			};
			if status == 0 {
				"pass"
			} else {
				failed = true;
				stopped = status != 1;
				"fail"
			}
		};
		let name = if test.name.chars().any(char::is_control) {
			test.name.escape_debug().to_string()
		} else {
			test.name.clone()
		};
		println!("{outcome} {} {name}", test.location.in_file(file));
	}
	Ok(i32::from(failed))
}

fn run_test(
	executable: &Executable,
	file: &str,
	index: usize,
	started: Instant,
	timeout: Duration,
	test_timeout: Duration,
) -> Result<i32, Failure> {
	let remaining = timeout.saturating_sub(started.elapsed());
	if !remaining.is_zero()
		&& let Some(status) = executable.test(index, remaining.min(test_timeout))?
	{
		return Ok(status);
	}
	if remaining <= test_timeout {
		eprintln!(
			"fa: {file}: file exceeded FA_TEST_TIMEOUT ({} s)",
			timeout.as_secs()
		);
	} else {
		eprintln!(
			"fa: {file}: test exceeded its timeout ({} ms)",
			test_timeout.as_millis()
		);
	}
	Ok(101)
}
