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

/// Only closed angle destinations can contain spaces. Keep punctuation inside URIs.
fn cited(notes: &str) -> BTreeSet<(PathBuf, bool)> {
	let mut paths = BTreeSet::new();
	let mut chars = notes.chars().peekable();
	let outer = "`>\"|";
	let punctuation = "*',;[";
	let boundary = |c: char| {
		c.is_whitespace() || outer.contains(c) || punctuation.contains(c) || "()".contains(c)
	};
	let after_angle = |&c: &char| boundary(c) || "]<>.:!?".contains(c);
	while chars.peek().is_some() {
		let link = chars
			.next_if_eq(&']')
			.and_then(|_| chars.next_if(|&c| "(:".contains(c)));
		if link.is_some() {
			while chars.next_if(|c| c.is_whitespace()).is_some() {}
		} else if chars.next_if(|&c| boundary(c) || c == '=').is_some() {
			continue;
		}
		let angle = chars.next_if_eq(&'<').is_some();
		// Commit the lookahead only for a closed angle destination.
		let after_opener = chars.clone();
		let bare = link.is_none();
		let prose = bare && !angle;
		let (mut parentheses, mut brackets) = (0, 0);
		// Before a path or URI marker, an assignment or call introduces its operand.
		let mut in_prefix = true;
		let mut uri = false;
		let mut word = String::new();
		while let Some(&c) = chars.peek() {
			let separator = punctuation.contains(c) || in_prefix && "=(".contains(c);
			match c {
				'<' | '>' | '\n' if angle => break,
				_ if bare && outer.contains(c) => break,
				_ if angle && (!bare || !in_prefix) => {}
				'<' if prose => {
					chars.next();
					break;
				}
				_ if c.is_whitespace() => break,
				')' if !angle && link != Some(':') && !uri && parentheses == 0 => break,
				']' if prose && brackets == 0 => break,
				_ if bare && !uri && parentheses == 0 && separator => break,
				_ => {}
			}
			chars.next();
			if !prose
				&& c == '\\'
				&& let Some(data) = chars.next_if(char::is_ascii_punctuation)
			{
				word.push_str(&format!("%{:02X}", data as u8));
				continue;
			}
			uri |= prose
				&& (matches!(c, '?' | '#')
					|| c == ':' && in_prefix
					|| word.is_empty() && "/\\".contains(c));
			in_prefix &= !"/\\%?#:".contains(c);
			parentheses += i32::from(c == '(') - i32::from(c == ')');
			brackets += i32::from(c == '[') - i32::from(c == ']');
			word.push(c);
		}
		if angle {
			let closed = chars.next_if_eq(&'>').is_some();
			let separate =
				!word.ends_with(char::is_whitespace) && chars.peek().is_none_or(after_angle);
			if !closed || bare && !separate {
				chars = after_opener;
				continue;
			}
		}
		let mut name = word.as_str();
		if prose {
			name = name.trim_end_matches([':', '!']);
			if !name.ends_with("/..") && !name.ends_with("/.") {
				name = name.trim_end_matches('.');
			}
			if name.starts_with('_') && name.ends_with('_') {
				name = name.trim_matches('_');
			}
		}
		if name.contains(['/', '%']) {
			paths.extend(resolve(name));
		}
	}
	paths
}

/// Normalize lexically, including canceled directories that need not exist.
fn resolve(name: &str) -> Option<(PathBuf, bool)> {
	let name = unescape(name.split(['#', '?']).next()?);
	if name.split('/').next()?.contains(':') || name.starts_with('\\') {
		return None;
	}
	let directory = matches!(name.rsplit('/').next()?, "" | "." | "..");
	["design/tasks", ""].into_iter().find_map(|base| {
		let mut path = PathBuf::from(base);
		for part in Path::new(&name).components() {
			match part {
				Component::Normal(name) => path.push(name),
				Component::ParentDir if path.pop() => {}
				Component::CurDir => {}
				_ => return None,
			}
		}
		path.starts_with(PREFIX).then_some((path, directory))
	})
}

/// Decode percent-escaped bytes after removing link punctuation and fragments.
fn unescape(name: &str) -> String {
	let mut parts = name.split('%');
	let mut bytes = parts.next().unwrap().as_bytes().to_vec();
	for part in parts {
		let digits = part.get(..2).unwrap_or("");
		if let Ok(byte) = u8::from_str_radix(digits, 16) {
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
	if !path.is_dir() {
		if path.extension().is_none_or(|extension| extension != "fa") {
			return Vec::new();
		}
		if let Some(package) = fa_codebase_parser::discover(path.parent().unwrap()).package
			&& fa_codebase_parser::is_package_source(path.strip_prefix(&package).unwrap())
		{
			return vec![package];
		}
		return vec![path.to_path_buf()];
	}
	if path.join("package.fa").exists() {
		return vec![path.to_path_buf()];
	}
	if path.join("main.fa").exists() {
		return programs(&path.join("main.fa"));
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
	for (path, directory) in paths {
		let full = root.join(&path);
		if !full.exists() || (directory && !full.is_dir()) {
			let suffix = if directory { "/" } else { "" };
			failures.push(format!("{}{suffix} doesn't exist", path.display()));
			continue;
		}
		for program in programs(&full) {
			if checked.insert(program.clone())
				&& let Some(message) = failure(&program)
			{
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
		[query](https://example.org/?file=design/reviews/repros/other.fa) \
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
		.map(|name| (Path::new(PREFIX).join(name), name.ends_with('/')))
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

#[test]
fn markup_preserves_the_complete_local_target() {
	for citation in [
		"`file=design/reviews/repros/a_b.fa`",
		"|design/reviews/repros/a_b.fa|",
		"_design/reviews/repros/a_b.fa_",
		"[case](../reviews/repros/a_b.fa)",
	] {
		assert_eq!(
			cited(citation),
			[(Path::new(PREFIX).join("a_b.fa"), false)].into(),
			"{citation}"
		);
	}
	for citation in [
		"[case](<../reviews/repros/a case.fa>)",
		"[case](../reviews/repros/a%20case.fa#L3)",
	] {
		assert_eq!(
			cited(citation),
			[(Path::new(PREFIX).join("a case.fa"), false)].into()
		);
	}
}

#[test]
fn expand_folders_before_selecting_package_sources() {
	let repository = tempfile::tempdir().unwrap();
	let root = repository.path();
	let package = root.join(PREFIX).join("sample");
	let group = package.join("library/(utils)");
	let examples = package.join("examples");
	fs::create_dir_all(&group).unwrap();
	fs::create_dir_all(&examples).unwrap();
	fs::write(package.join("package.fa"), "export = { name = \"sample\" }").unwrap();
	fs::write(group.join("main.fa"), "export = 1").unwrap();
	fs::write(examples.join("broken.fa"), "let n: Integer = \"x\"").unwrap();

	for citation in [
		"design/reviews/repros/sample/examples/broken.fa",
		"[file](../reviews/repros/sample/examples/broken.fa)",
		"[folder](../reviews/repros/sample/examples/)",
		"[file](../reviews/./repros/sample/examples/broken.fa)",
		"[file](../%72eviews/repr%6Fs/sample/examples/broken.fa)",
	] {
		let (count, failures) = check(root, &format!("design/reviews/repros/sample/ {citation}"));
		assert_eq!(count, 2, "{citation}");
		assert_eq!(failures.len(), 1);
		assert!(failures[0].contains("broken.fa") && failures[0].contains("[E-TYPE-1]"));
	}
	assert_eq!(programs(&group), std::slice::from_ref(&package));
	assert_eq!(programs(&group.join("main.fa")), [package]);
}

#[test]
fn group_members_must_exist_even_when_their_parent_is_cited() {
	for folder in ["(utils)", "%28utils%29", r"\(utils\)"] {
		let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
		let notes = format!(
			"design/reviews/repros/alpha-workers/keys-import/ \
			[file](../reviews/./repros/alpha-workers/keys-import/library/{folder}/missing.fa) \
			[artifact](x/../../reviews/repros/alpha-workers/keys-import/missing.py)"
		);
		let (_, failures) = check(&root, &notes);
		assert_eq!(
			failures,
			[
				"design/reviews/repros/alpha-workers/keys-import/library/(utils)/missing.fa doesn't exist",
				"design/reviews/repros/alpha-workers/keys-import/missing.py doesn't exist"
			]
		);
	}
}

#[test]
fn resolve_each_component_before_testing_scope() {
	for prefix in [
		"../reviews/repros",
		"../../design/reviews/repros",
		"design/reviews/repros",
	] {
		let path = format!("{prefix}/sample/bad.fa");
		let parts: Vec<_> = path.split('/').collect();
		for index in 0..parts.len() {
			for detour in [".", "x/..", "%2e", "x/%2E%2e"] {
				let mut changed = parts.clone();
				changed.insert(index, detour);
				let link = format!("[file]( {}#L2 \"title\")", changed.join("/"));
				assert_eq!(
					cited(&link),
					[(Path::new(PREFIX).join("sample/bad.fa"), false)].into(),
					"{link}"
				);
			}
		}
	}
}

#[test]
fn unrelated_destinations_do_not_contain_citations() {
	for prefix in [
		"note.md?file=",
		"other#file=",
		"../../../",
		"file:",
		"https://example.org/",
		"/",
		"../reviews/repros-more/",
		"outside/(",
	] {
		let notes = format!("[other]({prefix}design/reviews/repros/bad.fa)");
		assert!(cited(&notes).is_empty(), "{notes}");
	}
}

#[test]
fn a_file_cannot_satisfy_a_directory_citation() {
	let repository = tempfile::tempdir().unwrap();
	let folder = repository.path().join(PREFIX);
	fs::create_dir_all(&folder).unwrap();
	fs::write(folder.join("ok.fa"), "console.log(1)").unwrap();
	let file = "design/reviews/repros/ok.fa";
	for suffix in ["/", "/.", "/tmp/..", "%2F"] {
		for notes in [
			format!("{file} {file}{suffix}"),
			format!("{file}{suffix} {file}"),
		] {
			assert_eq!(
				check(repository.path(), &notes),
				(1, vec![format!("{file}/ doesn't exist")]),
				"{notes}"
			);
		}
	}
}

#[test]
fn comparisons_and_assignments_keep_the_following_citation() {
	let repository = tempfile::tempdir().unwrap();
	let root = repository.path();
	let folder = root.join(PREFIX);
	fs::create_dir_all(folder.join("sample/library/(utils)")).unwrap();
	fs::write(folder.join("ok.fa"), "console.log(1)").unwrap();
	fs::write(folder.join("bad.fa"), "let n: Integer = \"x\"").unwrap();
	fs::write(
		folder.join("sample/package.fa"),
		"export = { name = \"sample\" }",
	)
	.unwrap();
	for target in [
		"bad.fa",
		"sample/library/(utils)/missing.fa",
		"sample/missing.py",
	] {
		let path = format!("{PREFIX}{target}");
		let relative = format!("../reviews/repros/{target}");
		let control = "design/reviews/repros/ok.fa";
		let expected = check(root, &format!("{control} {path}"));
		assert_eq!(expected.1.len(), 1);
		if target == "bad.fa" {
			assert!(expected.1[0].contains("[E-TYPE-1]"));
		} else {
			assert_eq!(expected.1[0], format!("{path} doesn't exist"));
		}
		for note in [
			format!("`i < n` see `{path}`"),
			format!("i <n/2, see {path} then j > 0"),
			format!("i <= n, see [case](<{relative}>)"),
			format!("x<y;[case]({relative})"),
			format!("[case](<unclosed then `{path}`"),
			format!("--input={control};test_file={path}"),
			format!("{control},{path}"),
			format!("[{path}](note.md)"),
			format!("[ref]: {relative}"),
			format!("https://example.org/?q=a,{path} `--input={path}`"),
		] {
			assert_eq!(
				check(root, &format!("{control} {note}")),
				expected,
				"{note}"
			);
		}
	}
}

#[test]
fn uri_punctuation_does_not_start_a_new_citation() {
	let file = "design/reviews/repros/ok.fa";
	let other = "design/reviews/repros/bad.fa";
	for field in [
		format!("https://[::1]/?files[]=x,{other}"),
		format!("[ref]: note.md?names=x;file={other}"),
		format!("--input=https://example.org/a;test_file={other}"),
		format!("[case](note.md?list=x,{other})"),
		format!("{file}?files=x,{other}"),
		format!("{file}#items=x;{other}"),
		format!("outside/(a,{other})"),
	] {
		assert_eq!(
			cited(&format!("{field} {file}")),
			[(PathBuf::from(file), false)].into(),
			"{field}"
		);
	}
}
