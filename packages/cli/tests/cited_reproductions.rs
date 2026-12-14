//! Every program a task note cites under `design/reviews/repros/` exists
//! and passes `fa check`, unless its first line says `-- refused: <code>`:
//! then `fa check` reports that code. A cited folder is checked as a package
//! when it has `package.fa`, through its `main.fa`, else file by file and
//! subfolder by subfolder; a cited file other than `.fa` (a generator) only
//! has to exist. Check a cited Fa member through its package, once per entry.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

const PREFIX: &str = "design/reviews/repros/";

/// Repository paths and links relative to design/tasks name the same files.
fn cited(notes: &str) -> BTreeSet<PathBuf> {
	notes
		.split(|character: char| character.is_whitespace() || "`*[]()<>\"',;".contains(character))
		.filter_map(|word| {
			let word = word.trim_start_matches("./");
			let mut path = if word.starts_with("../") {
				PathBuf::from("design/tasks")
			} else if word.starts_with(PREFIX) {
				PathBuf::new()
			} else {
				return None;
			};
			let name = word
				.split(['#', '?'])
				.next()?
				.trim_end_matches(['.', ':', '!']);
			// Resolve decoded components without walking above the repository.
			for part in Path::new(&unescape(name)).components() {
				match part {
					Component::Normal(name) => path.push(name),
					Component::ParentDir if path.pop() => {}
					Component::CurDir => {}
					_ => return None,
				}
			}
			path.starts_with(PREFIX).then_some(path)
		})
		.collect()
}

/// Decode percent-escaped bytes after removing link punctuation and fragments.
fn unescape(name: &str) -> String {
	let mut parts = name.split('%');
	let mut bytes = parts.next().unwrap().as_bytes().to_vec();
	for part in parts {
		if let Some(byte) = part
			.get(..2)
			.and_then(|digits| u8::from_str_radix(digits, 16).ok())
		{
			bytes.push(byte);
			bytes.extend_from_slice(&part.as_bytes()[2..]);
		} else {
			bytes.push(b'%');
			bytes.extend_from_slice(part.as_bytes());
		}
	}
	String::from_utf8(bytes).unwrap_or_else(|_| name.to_owned())
}

/// The programs to check for one cited path (relative to the repository).
fn programs(path: &Path) -> Vec<PathBuf> {
	if !path.is_dir() && path.extension().is_none_or(|extension| extension != "fa") {
		return Vec::new();
	}
	if let Some(package) = path
		.ancestors()
		.take_while(|folder| !folder.ends_with(PREFIX))
		.find(|folder| folder.join("package.fa").is_file())
	{
		return vec![package.to_path_buf()];
	}
	if !path.is_dir() {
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
	let mut notes = String::new();
	for entry in fs::read_dir(root.join("design/tasks")).unwrap() {
		let path = entry.unwrap().path();
		if path.extension().is_some_and(|ext| ext == "md") {
			notes.push('\n');
			notes.push_str(&fs::read_to_string(path).unwrap());
		}
	}
	let (count, failures) = check(&root, &notes);
	println!("{count} cited programs");
	assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn check(root: &Path, notes: &str) -> (usize, Vec<String>) {
	let paths = cited(notes);
	assert!(!paths.is_empty(), "no cited reproductions found");
	let mut failures = Vec::new();
	let mut checked = BTreeSet::new();
	for path in paths {
		let full = root.join(&path);
		if !full.exists() {
			failures.push(format!("{} doesn't exist", path.display()));
			continue;
		}
		for program in programs(&full) {
			if !checked.insert(program.clone()) {
				continue;
			}
			if let Some(message) = failure(&program) {
				let shown = program
					.strip_prefix(root)
					.unwrap_or(&program)
					.display()
					.to_string();
				failures.push(format!("{shown} {message}"));
			}
		}
	}
	(checked.len(), failures)
}

#[test]
fn local_citations_ignore_prose_and_unrelated_links() {
	let notes = "`design/reviews/repros/one.fa`, design/reviews/repros/two.fa; \
		[file](../reviews/repros/one.fa#L3) [case](../reviews/repros/a%20case.fa#L1). \
		../reviews/repros/three.fa: [folder](../reviews/repros/examples/) \
		[via root](../../design/reviews/repros/four.fa) **design/reviews/repros/five.fa**! \
		[script](../reviews/repros/make.py) [note](../other.md) \
		[external](https://example.org/design/reviews/repros/other.fa) \
		[elsewhere](../reviews/repros/%2e%2e/outside.fa)";
	assert_eq!(
		cited(notes),
		[
			"one.fa",
			"two.fa",
			"a case.fa",
			"three.fa",
			"four.fa",
			"five.fa",
			"examples/",
			"make.py"
		]
		.map(|name| Path::new(PREFIX).join(name))
		.into()
	);
}

#[test]
fn check_members_exist_before_combining_package_checks() {
	let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
	let notes = "design/reviews/repros/alpha-transport/deep/ \
		[worker](../reviews/repros/alpha-transport/deep/application/Counter.worker.fa) \
		[missing](../reviews/repros/alpha-transport/deep/application/missing.fa) \
		[generator](../reviews/repros/alpha-workers/queue.c) \
		[refused](../reviews/repros/alpha-keys/consumed.fa)";
	let (count, failures) = check(&root, notes);
	assert_eq!(
		failures,
		["design/reviews/repros/alpha-transport/deep/application/missing.fa doesn't exist"]
	);
	assert_eq!(count, 2);
}

#[test]
fn a_link_to_a_library_file_checks_its_package() {
	let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
	let package = root.join(PREFIX).join("module-references/round2/p1");
	assert_eq!(
		programs(&package.join("library/frozenReader.fa")),
		[package]
	);
}

#[test]
fn citing_a_folder_with_main_keeps_explicit_sibling_checks() {
	let repository = tempfile::tempdir().unwrap();
	let folder = repository.path().join(PREFIX).join("case");
	fs::create_dir_all(&folder).unwrap();
	fs::write(folder.join("main.fa"), "console.log(1)").unwrap();
	fs::write(folder.join("other.fa"), "console.log(2)").unwrap();
	let notes = "design/reviews/repros/case/ design/reviews/repros/case/main.fa \
		`design/reviews/repros/case/other.fa` [same](../reviews/repros/case/other.fa)";
	assert_eq!(check(repository.path(), notes), (2, Vec::new()));
}
