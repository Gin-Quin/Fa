//! Reading the expectations a Fa program announces in its comments and checking a run
//! against them. `conformance/README.md` lists the expectations.

mod runs;

use std::fs;
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use fa_parser::{Severity, TypedSyntaxTree};

pub use runs::{Run, difference, run_executable, run_with_bun};

/// A target whose `Integer` bounds a program can depend on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
	Bun,
	Native,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Expectations {
	/// The only target of the program, when another one gives another result.
	pub target: Option<Target>,
	/// Whether some rounds of a parallel loop wait for others. The interpreter runs them in order.
	pub needs_threads: bool,
	/// The lines of standard output, in order.
	pub prints: Vec<String>,
	/// The exit status: 0 when the program announces none.
	pub exit: i32,
	/// The lines of standard error, in order.
	pub stderr: Vec<String>,
	/// The diagnostics of the checker, in the order of the source.
	pub diagnostics: Vec<ExpectedDiagnostic>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpectedDiagnostic {
	/// The line of the comment, counted from 1.
	pub line: usize,
	pub severity: Severity,
	pub code: String,
}

impl Expectations {
	pub fn concern(&self, target: Target) -> bool {
		self.target.is_none_or(|only| only == target)
	}
}

/// Reads the expectations of a parsed program. An error names the line of a comment that looks
/// like an expectation and is not one, so that a misspelled key never hides a check.
pub fn expectations(tree: &TypedSyntaxTree) -> Result<Expectations, String> {
	let mut expectations = Expectations::default();
	for comment in &tree.comments {
		let line = tree
			.source_map
			.line_col(comment.start)
			.map_or(0, |(line, _)| line + 1);
		record(
			&mut expectations,
			&tree.source[comment.start..comment.end],
			line,
		)?;
	}
	Ok(expectations)
}

/// Reads the expectations of a text whose expectations stand alone on their line, like a
/// program in the text form of the intermediate representation.
pub fn expectations_of_lines(text: &str) -> Result<Expectations, String> {
	let mut expectations = Expectations::default();
	for (index, line) in text.lines().enumerate() {
		record(&mut expectations, line.trim_start(), index + 1)?;
	}
	Ok(expectations)
}

fn record(expectations: &mut Expectations, comment: &str, line: usize) -> Result<(), String> {
	let Some((key, value)) = key_and_value(comment) else {
		return Ok(());
	};
	match key {
		"target" => {
			expectations.target = Some(match value.trim() {
				"bun" => Target::Bun,
				"native" => Target::Native,
				_ => return Err(format!("line {line}: unknown target `{value}`")),
			});
		}
		"needs" => match value.trim() {
			"threads" => expectations.needs_threads = true,
			_ => return Err(format!("line {line}: unknown need `{value}`")),
		},
		"prints" => expectations.prints.push(value.to_string()),
		"stderr" => expectations.stderr.push(value.to_string()),
		"exit" => {
			expectations.exit = value
				.trim()
				.parse()
				.map_err(|_| format!("line {line}: `{value}` is not an exit status"))?;
		}
		"error" | "warning" => {
			let severity = if key == "error" {
				Severity::Error
			} else {
				Severity::Warning
			};
			for code in value.split(',') {
				expectations.diagnostics.push(ExpectedDiagnostic {
					line,
					severity,
					code: code.trim().to_string(),
				});
			}
		}
		_ => return Err(format!("line {line}: unknown expectation `{key}`")),
	}
	Ok(())
}

/// Splits `-- key: value`. The key is one word of lowercase letters and hyphens, which tells an
/// expectation from a sentence.
fn key_and_value(comment: &str) -> Option<(&str, &str)> {
	let text = comment.strip_prefix("--")?.trim_start();
	let (key, value) = text.split_once(':')?;
	let is_key = !key.is_empty()
		&& key
			.chars()
			.all(|character| character.is_ascii_lowercase() || character == '-');
	is_key.then(|| (key, value.strip_prefix(' ').unwrap_or(value)))
}

/// Every level of the Fa programs, sorted by path.
pub fn levels() -> Vec<PathBuf> {
	level_folders("../../conformance")
}

/// One folder per program with several sources, sorted by level and path.
pub fn module_programs() -> Vec<PathBuf> {
	let mut programs = Vec::new();
	for level in level_folders("../../conformance/modules") {
		let start = programs.len();
		for entry in entries(&level) {
			let path = entry.path();
			if path.is_dir() {
				programs.push(path);
			}
		}
		assert!(programs.len() > start, "no program in {}", level.display());
	}
	programs.sort();
	programs
}

/// Every level of the shared IR corpus, sorted by path.
pub fn ir_levels() -> Vec<PathBuf> {
	level_folders("../../conformance/ir")
}

fn level_folders(root: &str) -> Vec<PathBuf> {
	let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(root);
	let mut levels: Vec<_> = entries(&root)
		.filter(|entry| entry.file_name().to_string_lossy().starts_with("level-"))
		.map(|entry| entry.path())
		.filter(|path| path.is_dir())
		.collect();
	assert!(!levels.is_empty(), "no level in {}", root.display());
	levels.sort();
	levels
}

/// Every `.fa` file under a folder, sorted by path.
pub fn programs(folder: &Path) -> Vec<PathBuf> {
	let mut found = Vec::new();
	collect_programs(folder, &mut found);
	found.sort();
	found
}

/// Does the work for every item, shared between the cores. The results keep the order of the
/// items, and a panic of the work goes on in the test.
pub fn on_every_core<Item: Sync, Output: Send>(
	items: &[Item],
	work: impl Fn(&Item) -> Output + Sync,
) -> Vec<Output> {
	let next = AtomicUsize::new(0);
	let share = || {
		let mut done = Vec::new();
		loop {
			let index = next.fetch_add(1, Ordering::Relaxed);
			let Some(item) = items.get(index) else {
				return done;
			};
			done.push((index, work(item)));
		}
	};
	let mut results: Vec<_> = thread::scope(|scope| {
		let cores = thread::available_parallelism().map_or(1, usize::from);
		let workers: Vec<_> = (0..cores).map(|_| scope.spawn(share)).collect();
		workers
			.into_iter()
			.flat_map(|worker| worker.join().unwrap_or_else(|panic| resume_unwind(panic)))
			.collect()
	});
	results.sort_by_key(|(index, _)| *index);
	results.into_iter().map(|(_, output)| output).collect()
}

fn entries(folder: &Path) -> impl Iterator<Item = fs::DirEntry> {
	fs::read_dir(folder)
		.unwrap_or_else(|error| panic!("Cannot read {}: {error}", folder.display()))
		.map(move |entry| {
			entry.unwrap_or_else(|error| {
				panic!("Cannot read an entry in {}: {error}", folder.display())
			})
		})
}

fn collect_programs(folder: &Path, found: &mut Vec<PathBuf>) {
	for entry in entries(folder) {
		let path = entry.path();
		if path.is_dir() {
			collect_programs(&path, found);
		} else if path.extension().is_some_and(|extension| extension == "fa") {
			found.push(path);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn read(source: &str) -> Result<Expectations, String> {
		expectations(&fa_parser::parse(source))
	}

	#[test]
	#[should_panic(expected = "Cannot read")]
	fn discovery_reports_an_unreadable_corpus() {
		let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
		programs(&file);
	}

	#[test]
	fn a_program_without_comment_expects_nothing() {
		assert_eq!(read("let a = 1\n"), Ok(Expectations::default()));
	}

	#[test]
	fn output_lines_keep_their_order_and_their_spaces() {
		let expectations = read("-- prints: one\n-- prints:   two  \n-- prints:\n").unwrap();
		assert_eq!(expectations.prints, ["one", "  two  ", ""]);
	}

	#[test]
	fn exit_status_and_standard_error() {
		let expectations = read("-- exit: 101\n-- stderr: stop: integer overflow\n").unwrap();
		assert_eq!(expectations.exit, 101);
		assert_eq!(expectations.stderr, ["stop: integer overflow"]);
	}

	#[test]
	fn diagnostics_carry_the_line_of_their_comment() {
		let source = "let a = 1\nlet a = 2 -- error: E-ONE, E-TWO\nlet b = a -- warning: W-ONE\n";
		let diagnostics = read(source).unwrap().diagnostics;
		let summary: Vec<(usize, Severity, &str)> = diagnostics
			.iter()
			.map(|diagnostic| {
				(
					diagnostic.line,
					diagnostic.severity,
					diagnostic.code.as_str(),
				)
			})
			.collect();
		assert_eq!(
			summary,
			[
				(2, Severity::Error, "E-ONE"),
				(2, Severity::Error, "E-TWO"),
				(3, Severity::Warning, "W-ONE"),
			]
		);
	}

	#[test]
	fn a_sentence_is_not_an_expectation() {
		let source = "-- Note: this is prose\n-- the result is: 4\n-- no colon here\n";
		assert_eq!(read(source), Ok(Expectations::default()));
	}

	#[test]
	fn two_hyphens_in_a_string_are_not_a_comment() {
		assert_eq!(
			read("let text = \"-- prints: no\"\n"),
			Ok(Expectations::default())
		);
	}

	#[test]
	fn an_unknown_key_is_refused() {
		assert_eq!(
			read("let a = 1\n-- print: typo\n"),
			Err("line 2: unknown expectation `print`".to_string())
		);
	}

	#[test]
	fn whole_line_comments_of_another_text_are_read_the_same_way() {
		let text = "-- prints: 55\nfunction %entry(): Void {\n\t-- exit: 101\n\tlocal a: String = \"-- prints: no\"\n}\n";
		let expectations = expectations_of_lines(text).unwrap();
		assert_eq!(expectations.prints, ["55"]);
		assert_eq!(expectations.exit, 101);
	}

	#[test]
	fn a_program_can_concern_one_target() {
		let both = read("let a = 1\n").unwrap();
		assert!(both.concern(Target::Bun) && both.concern(Target::Native));
		let native = read("-- target: native\n").unwrap();
		assert!(!native.concern(Target::Bun) && native.concern(Target::Native));
		assert_eq!(
			read("-- target: web\n"),
			Err("line 1: unknown target `web`".to_string())
		);
	}

	#[test]
	fn an_exit_status_must_be_a_number() {
		assert_eq!(
			read("-- exit: later\n"),
			Err("line 1: `later` is not an exit status".to_string())
		);
	}
}
