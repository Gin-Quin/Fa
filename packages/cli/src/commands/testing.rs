//! Run selected test files. All files are checked before selection because a focused test
//! in any one file changes which tests run in every file.

use std::env;
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use fa_driver::{Program, TestMode};

use super::{Failure, bun, sources};

const FILE_TIMEOUT_SECONDS: u64 = 300;

#[derive(Clone, Copy)]
pub enum Engine {
	Bun,
	Interpreter,
}

pub fn run(
	mut files: Vec<String>,
	engine: Engine,
	overflow_checks: Option<bool>,
) -> Result<i32, Failure> {
	let mut suites = Vec::new();
	let mut focused = false;
	let mut errors = false;
	let mut checked = Vec::new();
	let package = files.first().filter(|file| !fa_driver::is_test_file(file));
	if files.is_empty() || package.is_some() {
		if let Some(packages) = sources::packages(package.map(String::as_str))? {
			for package in packages {
				for path in package.tests() {
					let file = package.directory.join(path);
					let file = file
						.strip_prefix(sources::cwd()?)
						.unwrap_or(&file)
						.to_string_lossy()
						.into_owned();
					let compiled = sources::compile_member(&package, path, overflow_checks, true)?;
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
		let (compiled, timeout) = sources::compile_file(&file, overflow_checks, true)?;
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
		status |= run_file(&file, &program, engine, focused, timeout, test_timeout)?;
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
	engine: Engine,
	focused: bool,
	timeout: Duration,
	test_timeout: Duration,
) -> Result<i32, Failure> {
	let selected = |mode| mode == TestMode::Only || (!focused && mode == TestMode::Run);
	let module = match engine {
		Engine::Bun if program.tests.iter().any(|test| selected(test.mode)) => {
			Some(bun::Module::new(&fa_driver::javascript(program)?, "test")?)
		}
		_ => None,
	};
	let started = Instant::now();
	let mut failed = false;
	let mut stopped = false;
	for (index, test) in program.tests.iter().enumerate() {
		let outcome = if !selected(test.mode) {
			"skip"
		} else if stopped {
			"not run"
		} else {
			let status = match &module {
				Some(module) => run_test(module, file, index, started, timeout, test_timeout)?,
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
	module: &bun::Module,
	file: &str,
	index: usize,
	started: Instant,
	timeout: Duration,
	test_timeout: Duration,
) -> Result<i32, Failure> {
	let remaining = timeout.saturating_sub(started.elapsed());
	if !remaining.is_zero()
		&& let Some(status) = module.test(index, remaining.min(test_timeout))?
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
