use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::Expectations;

/// What a run of a program did.
pub struct Run {
	pub standard_output: String,
	pub standard_error: String,
	/// The exit status, or `None` when a signal ended the process.
	pub exit: Option<i32>,
}

impl Run {
	fn of(output: &Output) -> Self {
		Self {
			standard_output: String::from_utf8_lossy(&output.stdout).into_owned(),
			standard_error: String::from_utf8_lossy(&output.stderr).into_owned(),
			exit: output.status.code(),
		}
	}
}

impl Expectations {
	/// Compares a run with what the program announces: the lines of standard output and of
	/// standard error, exactly and in order, and the exit status. The error lists every
	/// difference.
	pub fn compare(&self, run: &Run) -> Result<(), String> {
		let mut problems = Vec::new();
		for (name, lines, actual) in [
			("standard output", &self.prints, &run.standard_output),
			("standard error", &self.stderr, &run.standard_error),
		] {
			let expected: String = lines.iter().map(|line| format!("{line}\n")).collect();
			if *actual != expected {
				problems.push(format!(
					"{name} differs:\n{}",
					difference(&expected, actual)
				));
			}
		}
		if run.exit != Some(self.exit) {
			problems.push(format!(
				"exit status {:?}, expected {}",
				run.exit, self.exit
			));
		}
		if problems.is_empty() {
			Ok(())
		} else {
			Err(problems.join("\n"))
		}
	}
}

/// Runs a JavaScript module with Bun, found through `PATH` or in `$HOME/.bun/bin`.
/// Panics with a clear message when Bun is not found.
pub fn run_with_bun(module: &Path) -> Run {
	// A terminal or `FORCE_COLOR` would make Bun color what the console writes.
	let output = Command::new(bun())
		.arg(module)
		.env("NO_COLOR", "1")
		.env_remove("FORCE_COLOR")
		.output()
		.unwrap_or_else(|error| panic!("cannot run Bun on {}: {error}", module.display()));
	Run::of(&output)
}

/// Runs a native program under a limit of time and of memory.
pub fn run_executable(executable: &Path) -> Run {
	let output = Command::new("bash")
		.args(["-c", "ulimit -v 4000000; exec timeout 60 \"$0\""])
		.arg(executable)
		.output()
		.unwrap_or_else(|error| panic!("cannot run {}: {error}", executable.display()));
	Run::of(&output)
}

/// Bun, found through `PATH` or where its installer puts it.
fn bun() -> PathBuf {
	let in_path: Vec<PathBuf> = env::var_os("PATH")
		.map(|paths| {
			env::split_paths(&paths)
				.map(|folder| folder.join("bun"))
				.collect()
		})
		.unwrap_or_default();
	let installed = env::var_os("HOME").map(|home| Path::new(&home).join(".bun/bin/bun"));
	in_path
		.into_iter()
		.chain(installed)
		.find(|path| path.is_file())
		.unwrap_or_else(|| {
			panic!("Bun is not found in PATH nor in $HOME/.bun/bin: the runs need it")
		})
}

/// The lines of `expected` missing from `actual` (`-`) and the lines `actual` adds (`+`),
/// around the longest common subsequence of lines.
pub fn difference(expected: &str, actual: &str) -> String {
	let expected: Vec<&str> = expected.lines().collect();
	let actual: Vec<&str> = actual.lines().collect();
	let mut common = vec![vec![0usize; actual.len() + 1]; expected.len() + 1];
	for left in (0..expected.len()).rev() {
		for right in (0..actual.len()).rev() {
			common[left][right] = if expected[left] == actual[right] {
				common[left + 1][right + 1] + 1
			} else {
				common[left + 1][right].max(common[left][right + 1])
			};
		}
	}
	let (mut left, mut right) = (0, 0);
	let mut lines = Vec::new();
	while left < expected.len() || right < actual.len() {
		if left < expected.len() && right < actual.len() && expected[left] == actual[right] {
			lines.push(format!("  {}", expected[left]));
			left += 1;
			right += 1;
		} else if left < expected.len()
			&& (right == actual.len() || common[left + 1][right] >= common[left][right + 1])
		{
			lines.push(format!("- {}", expected[left]));
			left += 1;
		} else {
			lines.push(format!("+ {}", actual[right]));
			right += 1;
		}
	}
	lines.join("\n")
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::expectations_of_lines;

	fn run(standard_output: &str, standard_error: &str, exit: Option<i32>) -> Run {
		Run {
			standard_output: standard_output.into(),
			standard_error: standard_error.into(),
			exit,
		}
	}

	#[test]
	fn a_run_can_match_all_expectations() {
		let expected = expectations_of_lines(
			"-- prints: one\n-- prints: two\n-- exit: 1\n-- stderr: stop\n-- stderr:   at here",
		)
		.unwrap();
		assert_eq!(
			expected.compare(&run("one\ntwo\n", "stop\n  at here\n", Some(1))),
			Ok(())
		);
		assert_eq!(
			Expectations::default().compare(&run("", "", Some(0))),
			Ok(())
		);
	}

	#[test]
	fn standard_output_includes_the_final_newline() {
		let expected = expectations_of_lines("-- prints: one").unwrap();
		assert!(expected.compare(&run("one", "", Some(0))).is_err());
	}

	#[test]
	fn unannounced_standard_error_must_be_empty() {
		let error = Expectations::default()
			.compare(&run("", "warning\n", Some(0)))
			.unwrap_err();
		assert_eq!(error, "standard error differs:\n+ warning");
	}

	#[test]
	fn standard_error_holds_nothing_but_the_announced_lines() {
		let expected = expectations_of_lines("-- exit: 101\n-- stderr: stop").unwrap();
		let error = expected
			.compare(&run("", "stop\n  at here\n", Some(101)))
			.unwrap_err();
		assert_eq!(error, "standard error differs:\n  stop\n+   at here");
	}

	#[test]
	fn a_signal_is_not_a_successful_exit() {
		let error = Expectations::default()
			.compare(&run("", "", None))
			.unwrap_err();
		assert!(error.contains("exit status None, expected 0"));
	}

	#[test]
	fn all_differences_are_reported_together() {
		let expected = expectations_of_lines(
			"-- prints: one\n-- prints: two\n-- exit: 1\n-- stderr: stop\n-- stderr: overflow",
		)
		.unwrap();
		let error = expected
			.compare(&run("two\none\n", "other error\n", Some(2)))
			.unwrap_err();
		assert!(error.contains("standard output differs:\n- one\n  two\n+ one"));
		assert!(error.contains("exit status Some(2), expected 1"));
		assert!(error.contains("standard error differs:\n- stop\n- overflow\n+ other error"));
	}

	#[test]
	fn difference_keeps_common_lines_and_marks_changes() {
		assert_eq!(
			difference("one\ntwo\nthree\n", "one\nthree\nfour\n"),
			"  one\n- two\n  three\n+ four"
		);
		assert_eq!(difference("", "one\n"), "+ one");
		assert_eq!(difference("one\n", ""), "- one");
	}
}
