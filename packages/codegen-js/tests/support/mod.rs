//! Running generated JavaScript with Bun and comparing texts.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use fa_codegen_js::{Style, generate};
use fa_conformance::Expectations;

/// The IR programs of a folder with their text, sorted by path.
pub fn programs(folder: &Path) -> Vec<(PathBuf, String)> {
	let mut programs: Vec<(PathBuf, String)> = fs::read_dir(folder)
		.into_iter()
		.flatten()
		.flatten()
		.map(|entry| entry.path())
		.filter(|path| path.extension().is_some_and(|extension| extension == "ir"))
		.map(|path| {
			let text = fs::read_to_string(&path).unwrap_or_default();
			(path, text)
		})
		.collect();
	programs.sort();
	programs
}

/// Parses, validates and generates a program, or says why it cannot.
pub fn javascript(text: &str, style: Style) -> Result<String, String> {
	let program = fa_ir::parse(text).map_err(|error| format!("does not parse: {error}"))?;
	fa_ir::validate(&program).map_err(|errors| format!("is not valid: {errors:?}"))?;
	generate(&program, style).map_err(|error| format!("is refused: {error}"))
}

/// Runs the program in both styles and compares what each run does with what the program
/// announces in its comments.
pub fn run_in_both_styles(path: &Path, text: &str) -> Result<(), String> {
	let expectations = fa_conformance::expectations_of_lines(text)?;
	for (style, suffix) in [(Style::Direct, "direct"), (Style::Presented, "presented")] {
		let javascript = javascript(text, style)?;
		let stem = path.file_stem().unwrap_or_default().to_string_lossy();
		let parent = path
			.parent()
			.and_then(Path::file_name)
			.unwrap_or_default()
			.to_string_lossy();
		let file = temporary_folder().join(format!("{parent}-{stem}.{suffix}.mjs"));
		fs::write(&file, &javascript)
			.map_err(|error| format!("cannot write {}: {error}", file.display()))?;
		compare(&file, &expectations)
			.map_err(|message| format!("{suffix} style: {message}\n{javascript}"))?;
	}
	Ok(())
}

fn temporary_folder() -> PathBuf {
	let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("codegen-js");
	fs::create_dir_all(&folder)
		.unwrap_or_else(|error| panic!("cannot create {}: {error}", folder.display()));
	folder
}

fn compare(file: &Path, expectations: &Expectations) -> Result<(), String> {
	let output = Command::new(bun())
		.arg(file)
		.output()
		.map_err(|error| format!("cannot run Bun: {error}"))?;
	let stdout = String::from_utf8_lossy(&output.stdout);
	let stderr = String::from_utf8_lossy(&output.stderr);
	let expected: String = expectations
		.prints
		.iter()
		.map(|line| format!("{line}\n"))
		.collect();
	let mut problems = Vec::new();
	if stdout != expected {
		problems.push(format!(
			"standard output differs:\n{}",
			difference(&expected, &stdout)
		));
	}
	if output.status.code() != Some(expectations.exit) {
		problems.push(format!(
			"exit status {:?}, expected {}",
			output.status.code(),
			expectations.exit
		));
	}
	for text in &expectations.stderr {
		if !stderr.contains(text.as_str()) {
			problems.push(format!("standard error does not contain `{text}`"));
		}
	}
	if problems.is_empty() {
		Ok(())
	} else {
		Err(format!(
			"{}\nstandard error:\n{stderr}",
			problems.join("\n")
		))
	}
}

/// Bun, found through `PATH` or where its installer puts it.
pub fn bun() -> PathBuf {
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
