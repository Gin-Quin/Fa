//! The list of the engine functions that still read the analyzed tree raw
//! (`design/resolved-forms.md` §5.1, task 2 of §7.3): `engine-contract.txt`.
//!
//! The compiler finds the raw reads (`tests/boundary.rs`); this test reads
//! only the marks, `#[expect(deprecated, reason = "raw: <slice>")]` on a
//! function of an engine, and checks:
//! - each engine root denies `deprecated` and `unfulfilled_lint_expectations`,
//!   and no engine source allows `deprecated` or writes a mark another way;
//! - every mark has its line, `<engine> <slice> <path> <function>`, and every
//!   line its mark. Lines only leave: `FA_UPDATE_CONTRACT=1` removes the lines
//!   whose mark is gone and refuses to add one; a new raw reader needs a hand
//!   edit of the file, which review sees as a `+` line;
//! - a slice is adopted by the three engines in one batch: the lines
//!   `slice <name> <engine>` name all three engines or none, unless a line
//!   `transition <name> <engine>` names the slice, and an engine that adopted
//!   a slice keeps no mark of it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Each engine: its name, the source directory its paths are relative to,
/// and the subdirectory of it that the engine is.
const ENGINES: [(&str, &str, &str); 3] = [
	("compile-time", "packages/analyzer/src", "comptime"),
	("javascript", "packages/codegen-js/src", ""),
	("llvm", "packages/codegen-llvm/src", ""),
];

/// The roots that deny the lints: the engines and the interpreter.
const ROOTS: [&str; 4] = [
	"packages/analyzer/src/comptime/mod.rs",
	"packages/codegen-js/src/lib.rs",
	"packages/codegen-llvm/src/lib.rs",
	"packages/interpreter/src/lib.rs",
];

const ROOT_POLICY: &str = "#![deny(deprecated, unfulfilled_lint_expectations)]";
const MARK: &str = "#[expect(deprecated, reason = \"raw: ";
const CONTRACT: &str = "packages/analyzer/tests/engine-contract.txt";

#[test]
fn the_contract_lists_every_raw_reader_of_the_engines() {
	let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
	let path = root.join(CONTRACT);
	let contract = fs::read_to_string(&path).unwrap_or_default();
	let (marks, mut problems) = scan(&root);
	if std::env::var_os("FA_UPDATE_CONTRACT").is_some() {
		match updated(&contract, &marks) {
			Ok(text) => fs::write(&path, text).expect("writes engine-contract.txt"),
			Err(added) => problems.extend(added),
		}
	} else {
		problems.extend(check(&contract, &marks));
	}
	assert!(problems.is_empty(), "{CONTRACT}:\n{}", problems.join("\n"));
}

#[test]
fn the_contract_rejects_each_broken_fixture() {
	let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/contract-fixtures");
	for (fixture, expected) in [
		(
			"mark-added",
			"a raw reader was added: `llvm 4 lower/mod.rs loop_value`",
		),
		(
			"same-total",
			"a raw reader was added: `javascript 3 generate/numbers.rs compare`",
		),
		(
			"same-total",
			"no longer reads raw: `javascript 3 generate/expressions.rs expr_value`",
		),
		(
			"slice-in-one-engine",
			"slice 3 is adopted by javascript only",
		),
		(
			"slice-still-marked",
			"slice 3 is adopted by llvm, which still reads it raw in lower/mod.rs",
		),
		(
			"combined-lint-attributes",
			"packages/codegen-js/src/generate/mod.rs:1: `#[allow(dead_code, deprecated)]`",
		),
		(
			"combined-lint-attributes",
			"packages/codegen-js/src/generate/mod.rs:4: `#[expect(dead_code, deprecated, reason = \"raw: 3\")]`",
		),
		(
			"combined-lint-attributes",
			"packages/codegen-js/src/generate/mod.rs:7: `#[cfg_attr(test, allow(",
		),
		(
			"same-name",
			"two marked functions are `llvm 3 lower/mod.rs same`",
		),
		(
			"unknown-engine",
			"unknown engine `typo_compile_time` in `slice 3 typo_compile_time`",
		),
		("unknown-engine", "slice 3 is adopted by javascript only"),
		(
			"lint-allowed",
			"packages/codegen-js/src/lib.rs does not deny",
		),
		(
			"lint-allowed",
			"packages/codegen-js/src/generate/mod.rs:1: `#![allow(deprecated)]`",
		),
		(
			"lint-allowed",
			"packages/codegen-llvm/src/lower/mod.rs:2: `#[expect(deprecated)]`",
		),
		(
			"lint-allowed",
			"packages/codegen-llvm/src/lower/mod.rs:6: a mark belongs on a function",
		),
	] {
		let root = fixtures.join(fixture);
		let contract = fs::read_to_string(root.join("engine-contract.txt")).unwrap_or_default();
		let (marks, mut problems) = scan(&root);
		problems.extend(check(&contract, &marks));
		assert!(
			problems.iter().any(|problem| problem.contains(expected)),
			"{fixture}: expected `{expected}`, got:\n{}",
			problems.join("\n")
		);
	}
}

#[test]
fn the_update_removes_lines_and_never_adds_one() {
	let contract = "# header\nslice 9 javascript\nllvm 4 lower/mod.rs gone  # reason\nllvm 1 lower/a.rs kept\n";
	let kept = vec!["llvm 1 lower/a.rs kept".to_string()];
	assert_eq!(
		updated(contract, &kept).unwrap(),
		"# header\nslice 9 javascript\nllvm 1 lower/a.rs kept\n"
	);
	let added = vec![
		"llvm 1 lower/a.rs kept".to_string(),
		"llvm 3 lower/b.rs new".to_string(),
	];
	assert!(updated(contract, &added).unwrap_err()[0].contains("llvm 3 lower/b.rs new"));
}

/// The marks of the engines under `root`, as contract lines, and the
/// problems of their sources and roots.
fn scan(root: &Path) -> (Vec<String>, Vec<String>) {
	let mut marks = Vec::new();
	let mut problems = Vec::new();
	for file in ROOTS {
		let text = fs::read_to_string(root.join(file)).unwrap_or_default();
		if !text.lines().any(|line| line.trim() == ROOT_POLICY) {
			problems.push(format!(
				"{file} does not deny the boundary's lints: add `{ROOT_POLICY}`"
			));
		}
	}
	for (engine, source, subdirectory) in ENGINES {
		let source = root.join(source);
		for file in rust_files(&source.join(subdirectory)) {
			let relative = file
				.strip_prefix(&source)
				.unwrap()
				.to_string_lossy()
				.into_owned();
			let shown = file
				.strip_prefix(root)
				.unwrap()
				.to_string_lossy()
				.into_owned();
			let text = fs::read_to_string(&file).unwrap();
			scan_file(
				&text,
				&shown,
				|slice, function| {
					marks.push(format!("{engine} {slice} {relative} {function}"));
				},
				&mut problems,
			);
		}
	}
	marks.sort();
	for pair in marks.windows(2).filter(|pair| pair[0] == pair[1]) {
		problems.push(format!(
			"two marked functions are `{}`: rename one, so that each mark has its own line",
			pair[0]
		));
	}
	(marks, problems)
}

/// Reports each mark of `text` with the function it is on. Every attribute is
/// read whatever its spelling (arguments in any order, over several lines,
/// inside `cfg_attr`): one that sets the level of a lint of the boundary is
/// either the root policy or a mark of the one form.
fn scan_file(
	text: &str,
	shown: &str,
	mut mark: impl FnMut(&str, &str),
	problems: &mut Vec<String>,
) {
	let code: Vec<&str> = text
		.lines()
		.map(|line| {
			if line.trim_start().starts_with("//") {
				""
			} else {
				line
			}
		})
		.collect();
	let code = code.join("\n");
	let mut from = 0;
	while let Some(offset) = code[from..].find('#') {
		let start = from + offset;
		from = start + 1;
		let Some(length) = attribute_length(&code[start..]) else {
			continue;
		};
		let end = start + length;
		let attribute = code[start..end]
			.split_whitespace()
			.collect::<Vec<_>>()
			.join(" ");
		if attribute == ROOT_POLICY || !sets_a_boundary_lint(&attribute) {
			continue;
		}
		let at = format!("{shown}:{}", code[..start].matches('\n').count() + 1);
		let slice = attribute
			.strip_prefix(MARK)
			.and_then(|rest| rest.strip_suffix("\")]"))
			.filter(|slice| !slice.contains('"'));
		let item = item_after(&code[end..]);
		match (slice, function_name(item)) {
			(Some(slice), Some(function)) => mark(slice, function),
			(Some(_), None) => problems.push(format!(
				"{at}: a mark belongs on a function, not on `{item}`"
			)),
			(None, _) => problems.push(format!(
				"{at}: `{attribute}` sets the level of a lint of the boundary: only the mark \
				 `{MARK}<slice>\")]` may, on a function"
			)),
		}
	}
}

/// The length of the attribute `text` starts with (`#[…]` or `#![…]`).
fn attribute_length(text: &str) -> Option<usize> {
	let body = text
		.strip_prefix("#[")
		.or_else(|| text.strip_prefix("#!["))?;
	let mut depth = 1;
	let mut in_string = false;
	let mut escaped = false;
	for (index, character) in body.char_indices() {
		match (in_string, escaped, character) {
			(true, true, _) => escaped = false,
			(true, false, '\\') => escaped = true,
			(true, false, '"') | (false, _, '"') => in_string = !in_string,
			(false, _, '[') => depth += 1,
			(false, _, ']') => {
				depth -= 1;
				if depth == 0 {
					return Some(text.len() - body.len() + index + 1);
				}
			}
			_ => {}
		}
	}
	None
}

/// Whether an attribute sets the level of `deprecated`, of
/// `unfulfilled_lint_expectations` or of their group `warnings`.
fn sets_a_boundary_lint(attribute: &str) -> bool {
	let without_strings: String = attribute.split('"').step_by(2).collect();
	let mut words = without_strings
		.split(|character: char| !character.is_alphanumeric() && character != '_')
		.filter(|word| !word.is_empty());
	let levels = ["allow", "expect", "warn", "deny", "forbid", "cfg_attr"];
	words.next().is_some_and(|name| levels.contains(&name))
		&& words
			.any(|word| ["deprecated", "unfulfilled_lint_expectations", "warnings"].contains(&word))
}

/// The first line of the item after an attribute, past the other attributes.
fn item_after(mut rest: &str) -> &str {
	while let Some(length) = attribute_length(rest.trim_start()) {
		rest = &rest.trim_start()[length..];
	}
	rest.trim_start().lines().next().unwrap_or("").trim()
}

/// The name of the function an item line declares.
fn function_name(item: &str) -> Option<&str> {
	let (_, rest) = item.split_once("fn ")?;
	let end = rest.find(|character: char| !character.is_alphanumeric() && character != '_')?;
	Some(&rest[..end]).filter(|name| !name.is_empty())
}

fn rust_files(directory: &Path) -> Vec<PathBuf> {
	let mut files = Vec::new();
	let Ok(entries) = fs::read_dir(directory) else {
		return files;
	};
	for path in entries.map(|entry| entry.unwrap().path()) {
		if path.is_dir() {
			files.extend(rust_files(&path));
		} else if path.extension().is_some_and(|extension| extension == "rs") {
			files.push(path);
		}
	}
	files
}

/// A line without its comment, or `None` for a comment or a blank line.
fn content(line: &str) -> Option<&str> {
	let line = line
		.split_once('#')
		.map_or(line, |(content, _)| content)
		.trim();
	(!line.is_empty()).then_some(line)
}

/// The problems of `contract` against the scanned `marks`.
fn check(contract: &str, marks: &[String]) -> Vec<String> {
	let mut problems = Vec::new();
	let mut listed = Vec::new();
	let mut adopted: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
	let mut transitions = BTreeSet::new();
	for line in contract.lines().filter_map(content) {
		let words: Vec<&str> = line.split_whitespace().collect();
		match words[..] {
			["slice" | "transition", _, engine]
				if !ENGINES.iter().any(|(name, _, _)| *name == engine) =>
			{
				problems.push(format!("unknown engine `{engine}` in `{line}`"));
			}
			["slice", slice, engine] => {
				adopted.entry(slice).or_default().insert(engine);
			}
			["transition", slice, _] => {
				transitions.insert(slice);
			}
			[_, _, _, _] => listed.push(words.join(" ")),
			_ => problems.push(format!("unreadable line `{line}`")),
		}
	}
	listed.sort();
	for pair in listed.windows(2).filter(|pair| pair[0] == pair[1]) {
		problems.push(format!("listed twice: `{}`", pair[0]));
	}
	for mark in marks.iter().filter(|mark| !listed.contains(mark)) {
		problems.push(format!(
			"a raw reader was added: `{mark}`. Lines only leave this file: read through \
			 fa_analyzer::lower, or add the line by hand for review"
		));
	}
	for line in listed.iter().filter(|line| !marks.contains(line)) {
		problems.push(format!(
			"no longer reads raw: `{line}`; run FA_UPDATE_CONTRACT=1"
		));
	}
	for (slice, engines) in &adopted {
		if engines.len() != ENGINES.len() && !transitions.contains(slice) {
			let engines: Vec<&str> = engines.iter().copied().collect();
			problems.push(format!(
				"slice {slice} is adopted by {} only: a slice is adopted by the three engines in one batch",
				engines.join(", ")
			));
		}
		for engine in engines {
			for mark in marks
				.iter()
				.filter(|mark| mark.split(' ').take(2).eq([*engine, *slice]))
			{
				let place = mark.splitn(3, ' ').nth(2).unwrap();
				problems.push(format!(
					"slice {slice} is adopted by {engine}, which still reads it raw in {place}"
				));
			}
		}
	}
	problems
}

/// `contract` without the lines whose mark is gone, or the marks that have
/// no line: the update never adds one.
fn updated(contract: &str, marks: &[String]) -> Result<String, Vec<String>> {
	let is_mark_line =
		|line: &str| content(line).is_some_and(|line| line.split_whitespace().count() == 4);
	let listed: Vec<String> = contract
		.lines()
		.filter(|line| is_mark_line(line))
		.map(|line| {
			content(line)
				.unwrap()
				.split_whitespace()
				.collect::<Vec<_>>()
				.join(" ")
		})
		.collect();
	let added: Vec<String> = marks
		.iter()
		.filter(|mark| !listed.contains(mark))
		.map(|mark| format!("refused: the update never adds `{mark}`; add it by hand for review"))
		.collect();
	if !added.is_empty() {
		return Err(added);
	}
	let kept = contract.lines().filter(|line| {
		!is_mark_line(line)
			|| marks.contains(
				&content(line)
					.unwrap()
					.split_whitespace()
					.collect::<Vec<_>>()
					.join(" "),
			)
	});
	Ok(kept.map(|line| format!("{line}\n")).collect())
}
