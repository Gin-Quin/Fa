//! Every program the task index or a task note cites under `design/reviews/repros/` exists
//! and passes `fa check`, unless its first line says `-- refused: <code>`:
//! then `fa check` reports that code. A cited folder is checked as a package
//! when it has `package.fa`, through its `main.fa`, else file by file and
//! subfolder by subfolder; a cited file other than `.fa` (a generator) only
//! has to exist.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PREFIX: &str = "design/reviews/repros/";

/// The paths `todo` cites under `PREFIX`, without the sentence's punctuation.
fn cited(todo: &str) -> BTreeSet<&str> {
	todo.match_indices(PREFIX)
		.map(|(start, _)| {
			let rest = &todo[start..];
			let end = rest
				.find(['`', ' ', ')', ',', ';', '\n'])
				.unwrap_or(rest.len());
			rest[..end].trim_end_matches(['.', ':'])
		})
		.collect()
}

/// The programs to check for one cited path (relative to the repository).
fn programs(path: &Path) -> Vec<PathBuf> {
	if !path.is_dir() {
		return vec![path.to_path_buf()];
	}
	if path.join("package.fa").exists() {
		return vec![path.to_path_buf()];
	}
	if path.join("main.fa").exists() {
		return vec![path.join("main.fa")];
	}
	let mut entries: Vec<PathBuf> = fs::read_dir(path)
		.unwrap()
		.map(|entry| entry.unwrap().path())
		.collect();
	entries.sort();
	entries
		.iter()
		.filter(|entry| {
			entry.is_dir() || entry.extension().is_some_and(|extension| extension == "fa")
		})
		.flat_map(|entry| programs(entry))
		.collect()
}

/// What is wrong with one program, if anything.
fn failure(program: &Path) -> Option<String> {
	let source = if program.is_dir() {
		program.join("package.fa")
	} else {
		program.to_path_buf()
	};
	if source.extension().is_none_or(|extension| extension != "fa") {
		return None;
	}
	let first_line = fs::read_to_string(&source)
		.unwrap()
		.lines()
		.next()
		.unwrap_or("")
		.to_string();
	let refused = first_line.strip_prefix("-- refused: ").map(str::trim);
	let output = Command::new(env!("CARGO_BIN_EXE_fa"))
		.arg("check")
		.arg(program.file_name().unwrap())
		.current_dir(program.parent().unwrap())
		.output()
		.unwrap();
	let printed = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
	match refused {
		None if output.status.success() => None,
		None => Some(format!(
			"is refused (mark it `-- refused: <code>` or repair it):\n{printed}"
		)),
		Some(code) if !output.status.success() && printed.contains(&format!("[{code}]")) => None,
		Some(code) => Some(format!("should be refused with {code}:\n{printed}")),
	}
}

#[test]
fn every_cited_reproduction_checks() {
	let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
	let mut todo = fs::read_to_string(root.join("design/todo.md")).unwrap();
	for entry in fs::read_dir(root.join("design/tasks")).unwrap() {
		let path = entry.unwrap().path();
		if path.extension().is_some_and(|ext| ext == "md") {
			todo.push('\n');
			todo.push_str(&fs::read_to_string(path).unwrap());
		}
	}
	let paths = cited(&todo);
	assert!(!paths.is_empty(), "no cited reproductions found");
	let mut failures = Vec::new();
	let mut count = 0;
	for path in paths {
		let full = root.join(path);
		if !full.exists() {
			failures.push(format!("{path} doesn't exist"));
			continue;
		}
		for program in programs(&full) {
			count += 1;
			if let Some(message) = failure(&program) {
				let shown = program
					.strip_prefix(&root)
					.unwrap_or(&program)
					.display()
					.to_string();
				failures.push(format!("{shown} {message}"));
			}
		}
	}
	println!("{count} cited programs");
	assert!(failures.is_empty(), "{}", failures.join("\n"));
}
