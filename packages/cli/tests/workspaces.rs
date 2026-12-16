//! End-to-end tests of workspaces, dependencies and the development commands
//! (advanced brief §16, §17, §19, §20): the workspace of
//! `tests/workspaces/demo` (two packages and a library, a sibling dependency),
//! Git dependencies served by local bare repositories (`FA_GITHUB_BASE` and
//! `git+file://` URLs, so no network is needed), the lockfile and
//! `fa update`, remote files (`file://`), `fa develop` and `fa test --watch`
//! with a scripted change, `fa preview`, `fa new workspace`, `fa help`.
//!
//! The tests that run programs need Bun, the Git tests need `git`; without
//! them, they print a message and pass.

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[path = "../../analyzer/tests/support/time_limit.rs"]
mod time_limit;

/// The environment of a test: its scratch folder and its caches.
struct Scratch {
	directory: PathBuf,
}

impl Scratch {
	fn new(name: &str) -> Self {
		let directory = Path::new(env!("CARGO_TARGET_TMPDIR"))
			.join("workspaces")
			.join(name);
		let _ = fs::remove_dir_all(&directory);
		fs::create_dir_all(&directory).unwrap();
		Self { directory }
	}

	/// A `fa` command run in a folder of the scratch, with its caches.
	fn command(&self, arguments: &[&str], directory: &Path) -> Command {
		let mut command = Command::new(env!("CARGO_BIN_EXE_fa"));
		command
			.args(arguments)
			.current_dir(directory)
			.env("FA_CACHE", self.directory.join("cache"))
			.env("XDG_CACHE_HOME", self.directory.join("xdg"))
			.env(
				"FA_GITHUB_BASE",
				format!("file://{}", self.directory.join("remote").display()),
			)
			// the "remote" sources of the tests are `file://` URLs
			.env("FA_TEST_FILE_SOURCES", "1")
			.env_remove("CI")
			.env_remove("FA_DEVELOP_RUNS");
		command
	}

	/// Runs `fa`: `(stdout, stderr, exit code)`.
	fn fa(&self, arguments: &[&str], directory: &Path) -> (String, String, i32) {
		let output = self
			.command(arguments, directory)
			.output()
			.expect("`fa` runs");
		(
			String::from_utf8_lossy(&output.stdout).to_string(),
			String::from_utf8_lossy(&output.stderr).to_string(),
			output.status.code().unwrap_or(-1),
		)
	}

	/// Writes files into a folder of the scratch.
	fn write(&self, folder: &str, files: &[(&str, &str)]) -> PathBuf {
		let folder = self.directory.join(folder);
		for (path, text) in files {
			let path = folder.join(path);
			fs::create_dir_all(path.parent().unwrap()).unwrap();
			fs::write(path, text).unwrap();
		}
		folder
	}
}

fn has_tool(name: &str) -> bool {
	let found = std::env::var_os("PATH").is_some_and(|path| {
		std::env::split_paths(&path).any(|directory| directory.join(name).is_file())
	}) || (name == "bun"
		&& std::env::var_os("HOME")
			.is_some_and(|home| PathBuf::from(home).join(".bun/bin/bun").is_file()));
	if !found {
		eprintln!("`{name}` is not installed: the test is skipped");
	}
	found
}

/// Copies a folder.
fn copy(from: &Path, to: &Path) {
	fs::create_dir_all(to).unwrap();
	for entry in fs::read_dir(from).unwrap() {
		let entry = entry.unwrap();
		let target = to.join(entry.file_name());
		if entry.file_type().unwrap().is_dir() {
			copy(&entry.path(), &target);
		} else {
			fs::copy(entry.path(), target).unwrap();
		}
	}
}

/// The demo workspace, copied into the scratch.
fn demo(scratch: &Scratch) -> PathBuf {
	let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/workspaces/demo");
	let root = scratch.directory.join("demo");
	copy(&fixture, &root);
	root
}

/// Runs `git` in a folder.
fn git(arguments: &[&str], directory: &Path) {
	let output = Command::new("git")
		.args(arguments)
		.current_dir(directory)
		.env("GIT_AUTHOR_NAME", "Fa")
		.env("GIT_AUTHOR_EMAIL", "fa@example.com")
		.env("GIT_COMMITTER_NAME", "Fa")
		.env("GIT_COMMITTER_EMAIL", "fa@example.com")
		.output()
		.expect("git runs");
	assert!(
		output.status.success(),
		"git {arguments:?}: {}",
		String::from_utf8_lossy(&output.stderr)
	);
}

/// A Git repository served from the scratch (`remote/<owner>/<name>.git`),
/// and its working copy, to publish versions of a library.
struct Repository {
	work: PathBuf,
}

impl Repository {
	fn new(scratch: &Scratch, owner: &str, name: &str) -> Self {
		let bare = scratch
			.directory
			.join("remote")
			.join(owner)
			.join(format!("{name}.git"));
		fs::create_dir_all(&bare).unwrap();
		git(&["init", "--quiet", "--bare"], &bare);
		let work = scratch.directory.join("work").join(owner).join(name);
		fs::create_dir_all(&work).unwrap();
		git(&["init", "--quiet"], &work);
		git(
			&["remote", "add", "origin", &bare.display().to_string()],
			&work,
		);
		Self { work }
	}

	/// Commits files with `package.fa` at `version`, tags it (`tag`), and
	/// pushes it.
	fn release(&self, name: &str, version: &str, tag: &str, files: &[(&str, &str)]) {
		let package = format!("export = {{\n\tname = \"{name}\"\n\tversion = \"{version}\"\n}}\n");
		fs::write(self.work.join("package.fa"), package).unwrap();
		for (path, text) in files {
			let path = self.work.join(path);
			fs::create_dir_all(path.parent().unwrap()).unwrap();
			fs::write(path, text).unwrap();
		}
		git(&["add", "-A"], &self.work);
		git(&["commit", "--quiet", "-m", version], &self.work);
		git(&["tag", tag], &self.work);
		git(
			&[
				"push",
				"--quiet",
				"origin",
				"HEAD:refs/heads/main",
				"--tags",
			],
			&self.work,
		);
	}
}

fn lockfile(folder: &Path) -> String {
	fs::read_to_string(folder.join("dependencies.lock")).unwrap_or_default()
}

/// A lockfile whose first hash is changed (still a valid hash).
fn tamper_hash(lockfile: &str) -> String {
	let start = lockfile.find("hash = \"sha256:").expect("a hash") + "hash = \"sha256:".len();
	let digit = if lockfile[start..].starts_with('0') {
		"1"
	} else {
		"0"
	};
	format!("{}{digit}{}", &lockfile[..start], &lockfile[start + 1..])
}

#[test]
fn a_workspace_runs_each_command_on_the_packages_that_implement_it() {
	let scratch = Scratch::new("demo-commands");
	let root = demo(&scratch);
	let (_, stderr, code) = scratch.fa(&["check"], &root);
	assert_eq!(code, 0, "{stderr}");
	for package in ["api", "docs", "shared"] {
		assert!(
			stderr.contains(&format!("fa check: package `{package}`")),
			"{stderr}"
		);
	}
	// inside a package, only that package
	let api = root.join("packages/applications/api");
	let (_, stderr, code) = scratch.fa(&["check"], &api);
	assert_eq!((code, stderr.as_str()), (0, ""));
	let (_, stderr, code) = scratch.fa(&["check", "farm"], &root);
	assert_eq!(code, 1);
	assert!(
		stderr.contains("error[CLI004]: the workspace has no package named `farm`: its packages are `api`, `docs`, `shared`"),
		"{stderr}"
	);
	// no lockfile for sibling packages
	assert!(!root.join("dependencies.lock").exists());
	if !has_tool("bun") {
		return;
	}
	let (stdout, stderr, code) = scratch.fa(&["test"], &root);
	assert_eq!(code, 0, "{stdout}{stderr}");
	assert!(stderr.contains("fa test: package `api`"), "{stderr}");
	assert!(stderr.contains("fa test: package `shared`"), "{stderr}");
	assert!(
		!stderr.contains("package `docs`"),
		"docs has no tests: {stderr}"
	);
	assert!(
		stdout.contains("✓ welcomes with the shared greeting"),
		"{stdout}"
	);
	assert!(stdout.contains("✓ greets a farmer"), "{stdout}");
	let (stdout, stderr, code) = scratch.fa(&["test", "shared"], &root);
	assert_eq!(code, 0, "{stderr}");
	assert_eq!(stdout, "✓ greets a farmer\n\n1 passed, 0 failed\n");
	let (stdout, stderr, code) = scratch.fa(&["run", "api", "Cy"], &root);
	assert_eq!(
		(stdout.as_str(), code),
		("Hello, Cy! (1 cows)\nHello, Bo! (3 cows)\n", 0),
		"{stderr}"
	);
	// `build.output` of the workspace is a default of its packages
	let (_, stderr, code) = scratch.fa(&["build", "--minify=false"], &root);
	assert_eq!(code, 0, "{stderr}");
	let output = api.join("out/bun");
	assert!(output.join("main.js").is_file(), "{stderr}");
	assert!(
		output
			.join("$dependencies/shared/library/greet.js")
			.is_file(),
		"the sibling package is built from source"
	);
	assert!(
		!root.join("packages/docs/out").exists(),
		"docs has no application"
	);
	let (stdout, stderr, code) = scratch.fa(&["preview", "api"], &root);
	assert_eq!(
		(stdout.as_str(), code),
		("Hello, Ada! (1 cows)\nHello, Bo! (3 cows)\n", 0),
		"{stderr}"
	);
	let (_, stderr, code) = scratch.fa(&["preview", "api", "--target=node"], &root);
	assert_eq!(code, 1);
	assert!(stderr.contains("CLI006"), "{stderr}");
}

#[test]
fn the_dependencies_of_a_dependency_are_not_visible() {
	let scratch = Scratch::new("hidden");
	let root = scratch.write(
		"hidden",
		&[
			("workspace.fa", "export = { name = \"hidden\" }\n"),
			("packages/util/package.fa", "export = { name = \"util\" }\n"),
			(
				"packages/util/library/twice.fa",
				"export function = (x: Integer): Integer => x * 2\n",
			),
			("packages/core/package.fa", "export = { name = \"core\" }\n"),
			(
				"packages/core/dependencies.fa",
				"export = { util = \"../util\" }\n",
			),
			(
				"packages/core/library/four.fa",
				"export function = (): Integer => util.twice(2)\n",
			),
			("packages/app/package.fa", "export = { name = \"app\" }\n"),
			(
				"packages/app/dependencies.fa",
				"export = { core = \"../core\" }\n",
			),
			(
				"packages/app/application/main.fa",
				"export function = () => {\n\tconsole.log(core.four(), util.twice(1))\n}\n",
			),
		],
	);
	let (_, stderr, code) = scratch.fa(&["check", "app"], &root);
	assert_eq!(code, 1, "{stderr}");
	assert!(
		stderr.contains("packages/app/application/main.fa:2:") && stderr.contains("`util`"),
		"`util` is a dependency of `core`, not of `app`: {stderr}"
	);
	assert!(!stderr.contains("core/library"), "{stderr}");
	// a path that isn't a package of the workspace
	fs::write(
		root.join("packages/app/dependencies.fa"),
		"export = { core = \"../core\", other = \"../../elsewhere\" }\n",
	)
	.unwrap();
	let (_, stderr, code) = scratch.fa(&["check", "app"], &root);
	assert_eq!(code, 1);
	assert!(stderr.contains("error[DEP008]"), "{stderr}");
	// a key that is a root entry of the package
	fs::create_dir_all(root.join("packages/app/library")).unwrap();
	fs::write(root.join("packages/app/library/core.fa"), "export = 1\n").unwrap();
	fs::write(
		root.join("packages/app/dependencies.fa"),
		"export = { core = \"../core\" }\n",
	)
	.unwrap();
	let (_, stderr, code) = scratch.fa(&["check", "app"], &root);
	assert_eq!(code, 1);
	assert!(stderr.contains("error[DEP005]"), "{stderr}");
}

#[test]
fn git_dependencies_are_resolved_locked_and_updated() {
	if !has_tool("git") {
		return;
	}
	let scratch = Scratch::new("git");
	let farm = Repository::new(&scratch, "farmers", "farm");
	let cows = |count: &str| format!("export function = (): Integer => {count}\n");
	farm.release(
		"farm",
		"1.0.0",
		"v1.0.0",
		&[("library/cows.fa", &cows("10"))],
	);
	farm.release(
		"farm",
		"1.1.0",
		"1.1.0",
		&[("library/cows.fa", &cows("11"))],
	);
	farm.release(
		"farm",
		"2.0.0",
		"v2.0.0",
		&[("library/cows.fa", &cows("20"))],
	);
	farm.release(
		"farm",
		"2.1.0-beta.1",
		"v2.1.0-beta.1",
		&[("library/cows.fa", &cows("21"))],
	);
	let package = scratch.write(
		"app",
		&[
			("package.fa", "export = { name = \"app\" }\n"),
			(
				"dependencies.fa",
				"export = {\n\tfarm = \"github:farmers/farm@1\"\n\tnext = \"github:farmers/farm@2\"\n}\n",
			),
			(
				"application/main.fa",
				"export function = () => {\n\tlet total: Integer = farm.cows() + next.cows()\n\tconsole.log(total)\n}\n",
			),
		],
	);
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 0, "{stderr}");
	// both majors are locked, the latest release of each (not the beta)
	let locked = lockfile(&package);
	assert!(
		locked.starts_with("-- dependencies.lock: generated by `fa`, do not edit\nexport = [\n\t{\n\t\tsource = \"github:farmers/farm\"\n\t\tversion = \"1.1.0\"\n\t\tcommit = \""),
		"{locked}"
	);
	assert!(locked.contains("\t\tversion = \"2.0.0\"\n"), "{locked}");
	assert_eq!(locked.matches("hash = \"sha256:").count(), 2, "{locked}");
	if has_tool("bun") {
		let (stdout, stderr, code) = scratch.fa(&["run", "."], &package);
		assert_eq!((stdout.as_str(), code), ("31\n", 0), "{stderr}");
	}
	// a new release doesn't change a locked version
	farm.release(
		"farm",
		"1.2.0",
		"v1.2.0",
		&[("library/cows.fa", &cows("12"))],
	);
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 0, "{stderr}");
	assert_eq!(lockfile(&package), locked);
	// locked and cached: no network needed
	let remote = scratch.directory.join("remote");
	let away = scratch.directory.join("remote-away");
	fs::rename(&remote, &away).unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 0, "offline: {stderr}");
	fs::rename(&away, &remote).unwrap();
	// `fa update farm` accepts the new version
	let (_, stderr, code) = scratch.fa(&["update", "farm"], &package);
	assert_eq!(code, 0, "{stderr}");
	assert!(
		stderr.contains("fa update: github:farmers/farm 1.1.0 -> 1.2.0"),
		"{stderr}"
	);
	let updated = lockfile(&package);
	assert!(updated.contains("version = \"1.2.0\""), "{updated}");
	assert!(updated.contains("version = \"2.0.0\""), "{updated}");
	let (_, stderr, code) = scratch.fa(&["update", "weather"], &package);
	assert_eq!(code, 1);
	assert!(
		stderr.contains("no dependency is named `weather`"),
		"{stderr}"
	);
	// a content that doesn't match its hash (an empty cache, a changed hash)
	fs::remove_dir_all(scratch.directory.join("cache/sources")).unwrap();
	let tampered = tamper_hash(&updated);
	fs::write(package.join("dependencies.lock"), &tampered).unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 1);
	assert!(
		stderr.contains("error[DEP001]: the content of `farm` changed since it was locked")
			&& stderr.contains("help: run `fa update farm` to accept the new version"),
		"{stderr}"
	);
	let (_, stderr, code) = scratch.fa(&["update"], &package);
	assert_eq!(code, 0, "{stderr}");
	assert_eq!(lockfile(&package), updated);
	// an exact pre-release
	fs::write(
		package.join("dependencies.fa"),
		"export = {\n\tfarm = \"github:farmers/farm@1.0\"\n\tnext = \"github:farmers/farm@2.1.0-beta.1\"\n}\n",
	)
	.unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 0, "{stderr}");
	let exact = lockfile(&package);
	assert!(exact.contains("version = \"1.0.0\""), "{exact}");
	assert!(exact.contains("version = \"2.1.0-beta.1\""), "{exact}");
	assert!(
		!exact.contains("version = \"1.2.0\""),
		"unused entries are removed: {exact}"
	);
}

#[test]
fn versions_are_shared_by_the_workspace_and_transitive() {
	if !has_tool("git") {
		return;
	}
	let scratch = Scratch::new("git-workspace");
	let soil = Repository::new(&scratch, "farmers", "soil");
	soil.release(
		"soil",
		"0.3.0",
		"v0.3.0",
		&[("library/ph.fa", "export function = (): Integer => 7\n")],
	);
	let farm = Repository::new(&scratch, "farmers", "farm");
	let soil_url = format!(
		"git+file://{}@0",
		scratch.directory.join("remote/farmers/soil.git").display()
	);
	farm.release(
		"farm",
		"4.2.1",
		"v4.2.1",
		&[
			(
				"dependencies.fa",
				&format!("export = {{ soil = \"{soil_url}\" }}\n"),
			),
			(
				"library/cows.fa",
				"export function = (): Integer => soil.ph() * 6\n",
			),
		],
	);
	farm.release(
		"farm",
		"4.3.0",
		"v4.3.0",
		&[(
			"library/cows.fa",
			"export function = (): Integer => soil.ph() * 7\n",
		)],
	);
	let root = scratch.write(
		"farmland",
		&[
			("workspace.fa", "export = { name = \"farmland\" }\n"),
			(
				"dependencies.fa",
				"export = { farm = \"github:farmers/farm@4\" }\n",
			),
			("packages/a/package.fa", "export = { name = \"a\" }\n"),
			(
				"packages/a/application/main.fa",
				"export function = () => {\n\tconsole.log(farm.cows())\n}\n",
			),
			("packages/b/package.fa", "export = { name = \"b\" }\n"),
			(
				"packages/b/dependencies.fa",
				"export = { farm = \"github:farmers/farm@4.2\" }\n",
			),
			(
				"packages/b/application/main.fa",
				"export function = () => {\n\tconsole.log(farm.cows(), soil.ph())\n}\n",
			),
		],
	);
	// one version for both packages: 4.2.x satisfies `@4` and `@4.2`
	let (_, stderr, code) = scratch.fa(&["check", "a"], &root);
	assert_eq!(code, 0, "{stderr}");
	let locked = lockfile(&root);
	assert!(locked.contains("version = \"4.2.1\""), "{locked}");
	assert!(!locked.contains("version = \"4.3.0\""), "{locked}");
	assert!(
		locked.contains("source = \"git+file://"),
		"the dependency of a dependency is locked: {locked}"
	);
	assert!(locked.contains("version = \"0.3.0\""), "{locked}");
	assert!(!root.join("packages/a/dependencies.lock").exists());
	// `soil` is a dependency of `farm`, not of `b`
	let (_, stderr, code) = scratch.fa(&["check", "b"], &root);
	assert_eq!(code, 1);
	assert!(
		stderr.contains("packages/b/application/main.fa:2:") && stderr.contains("`soil`"),
		"{stderr}"
	);
	// no version satisfies both ranges
	fs::write(
		root.join("packages/b/dependencies.fa"),
		"export = { farm = \"github:farmers/farm@4.2.1\" }\n",
	)
	.unwrap();
	fs::write(
		root.join("packages/a/dependencies.fa"),
		"export = { farm = \"github:farmers/farm@4.3\" }\n",
	)
	.unwrap();
	let (_, stderr, code) = scratch.fa(&["check", "a"], &root);
	assert_eq!(code, 1);
	assert!(
		stderr.contains(
			"error[DEP002]: no version 4.x of `github:farmers/farm` satisfies every range"
		) && stderr.contains("@4.3 is requested by `a`")
			&& stderr.contains("@4.2.1 is requested by `b`"),
		"{stderr}"
	);
	if !has_tool("bun") {
		return;
	}
	fs::write(root.join("packages/a/dependencies.fa"), "export = {}\n").unwrap();
	fs::write(root.join("packages/b/dependencies.fa"), "export = {}\n").unwrap();
	let (_, stderr, code) = scratch.fa(&["update"], &root);
	assert_eq!(code, 0, "{stderr}");
	let (stdout, stderr, code) = scratch.fa(&["run", "a"], &root);
	assert_eq!((stdout.as_str(), code), ("49\n", 0), "{stderr}");
}

/// A `DependencySource` with `generate` (architecture/dependencies.md,
/// "Loading types from an API"): the source is fetched and locked, then
/// `generate` runs on its content on the compile-time interpreter, and the
/// Fa source it returns is the dependency.
#[test]
fn generated_dependencies_run_generate_on_their_locked_source() {
	let scratch = Scratch::new("generated");
	let served = scratch.write("served", &[("v1/schema.txt", "celsius")]);
	let schema = format!("file://{}/v1/schema.txt", served.display());
	let dependencies = format!(
		"type Generated = {{\n\tsource: String\n\tgenerate: (content: String) => String\n}}\n\nfunction quoted = (url: String): Generated => {{\n\treturn {{\n\t\tsource = url\n\t\tgenerate = (content: String): String => \"export function = (): String => \\\"{{content}}\\\"\\n\"\n\t}}\n}}\n\nexport = {{\n\tweather = quoted(\"{schema}\")\n\tplain = {{\n\t\tsource = \"{schema}\"\n\t\tgenerate = (content: String): String => \"export = \\\"{{content}}!\\\"\\n\"\n\t}}\n}}\n"
	);
	let package = scratch.write(
		"app",
		&[
			("package.fa", "export = { name = \"app\" }\n"),
			("dependencies.fa", &dependencies),
			(
				"application/main.fa",
				"export function = () => {\n\tconsole.log(weather(), plain)\n}\n",
			),
		],
	);
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 0, "{stderr}");
	let locked = lockfile(&package);
	assert!(
		locked.contains(&format!("source = \"{schema}\"\n\t\thash = \"sha256:")),
		"the source is locked: {locked}"
	);
	if has_tool("bun") {
		let (stdout, stderr, code) = scratch.fa(&["run", "."], &package);
		assert_eq!(
			(stdout.as_str(), code),
			("celsius celsius!\n", 0),
			"{stderr}"
		);
	}
	// the generated code is checked like any dependency
	fs::write(
		package.join("application/main.fa"),
		"export function = () => {\n\tlet degrees: Integer = weather()\n}\n",
	)
	.unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 1);
	assert!(stderr.contains("E-TYPE-1"), "{stderr}");
	// the source changes: locked like any other
	fs::write(served.join("v1/schema.txt"), "kelvin").unwrap();
	fs::remove_dir_all(scratch.directory.join("cache")).unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 1);
	assert!(
		stderr.contains("error[DEP001]: the content of `plain` changed since it was locked"),
		"{stderr}"
	);
	// a `generate` that stops
	fs::write(
		package.join("dependencies.fa"),
		format!(
			"export = {{\n\tweather = {{\n\t\tsource = \"{schema}\"\n\t\tgenerate = (content: String): String => {{\n\t\t\tassert content == \"rain\"\n\t\t\treturn content\n\t\t}}\n\t}}\n}}\n"
		),
	)
	.unwrap();
	let (_, stderr, code) = scratch.fa(&["update"], &package);
	assert_eq!(code, 1);
	assert!(
		stderr.contains("error[DEP010]: the `generate` of `weather` failed: "),
		"{stderr}"
	);
	// a source that isn't a file
	fs::write(
		package.join("dependencies.fa"),
		"export = {\n\tweather = {\n\t\tsource = \"github:farmers/farm@1\"\n\t\tgenerate = (content: String): String => content\n\t}\n}\n",
	)
	.unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 1);
	assert!(
		stderr.contains("the `source` of `weather` is the URL of a file"),
		"{stderr}"
	);
}

/// `@import` (architecture/dependencies.md, "Inline imports" and "Loading
/// types from an API"): a remote module imported in the code, and a
/// library imported by `dependencies.fa` whose function makes the
/// `DependencySource` of a dependency; every source is locked.
#[test]
fn imported_sources_are_resolved_and_locked() {
	if !has_tool("git") {
		return;
	}
	let scratch = Scratch::new("import");
	let openapi = Repository::new(&scratch, "example", "fa-openapi");
	openapi.release(
		"openapi",
		"1.0.0",
		"v1.0.0",
		&[(
			"library/openapi.fa",
			"export function = (url: String): { source: String, generate: (content: String) => String } => {\n\treturn {\n\t\tsource = url\n\t\tgenerate = (content: String): String => \"export function = (): String => \\\"{content}\\\"\\n\"\n\t}\n}\n",
		)],
	);
	// a remote file imports another one
	let served = scratch.directory.join("served");
	let units = format!("file://{}/v3/units.fa", served.display());
	scratch.write(
		"served",
		&[
			("v1/schema.txt", "celsius"),
			(
				"v2/types.fa",
				&format!(
					"use units = @import(\"{units}\")\nuse {{ openapi }} = @import(\"github:example/fa-openapi@1\")\n\nexport namespace = {{\n\tfunction degrees = (): Integer => units() * 3\n\tfunction origin = (): String => openapi(\"x\").source\n}}\n"
				),
			),
			("v3/units.fa", "export function = (): Integer => 7\n"),
		],
	);
	let schema = format!("file://{}/v1/schema.txt", served.display());
	let types = format!("file://{}/v2/types.fa", served.display());
	let package = scratch.write(
		"app",
		&[
			("package.fa", "export = { name = \"app\" }\n"),
			(
				"dependencies.fa",
				&format!(
					"use {{ openapi }} = @import(\"github:example/fa-openapi@1\")\n\nexport = {{\n\tweather = openapi(\"{schema}\")\n}}\n"
				),
			),
			(
				"application/main.fa",
				&format!(
					"use remote = @import(\"{types}\")\n\nexport function = () => {{\n\tconsole.log(weather(), remote.degrees(), remote.origin())\n}}\n"
				),
			),
		],
	);
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 0, "{stderr}");
	let locked = lockfile(&package);
	for source in ["github:example/fa-openapi", &schema, &types, &units] {
		assert!(
			locked.contains(&format!("source = \"{source}\"")),
			"{source}: {locked}"
		);
	}
	if has_tool("bun") {
		let (stdout, stderr, code) = scratch.fa(&["run", "."], &package);
		assert_eq!((stdout.as_str(), code), ("celsius 21 x\n", 0), "{stderr}");
	}
	// a local source
	fs::write(
		package.join("application/main.fa"),
		"use helper = @import(\"./helper.fa\")\n\nexport function = () => {}\n",
	)
	.unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 1);
	assert!(
		stderr.contains("error[META010]: `@import(\"./helper.fa\")` names a local folder"),
		"{stderr}"
	);
}

/// A package outside a workspace depends on a local folder holding a
/// package, locked by its content (design/decisions.md, "Path dependencies
/// outside a workspace").
#[test]
fn path_dependencies_outside_a_workspace_are_locked_by_their_content() {
	let scratch = Scratch::new("paths");
	let shared = scratch.write(
		"shared",
		&[
			("package.fa", "export = { name = \"shared\" }\n"),
			("dependencies.fa", "export = {\n\tunits = \"../units\"\n}\n"),
			(
				"library/greet.fa",
				"export function = (name: String): String => \"Hello, {name}{units.mark()}\"\n",
			),
		],
	);
	scratch.write(
		"units",
		&[
			("package.fa", "export = { name = \"units\" }\n"),
			("library/mark.fa", "export function = (): String => \"!\"\n"),
		],
	);
	let package = scratch.write(
		"app",
		&[
			("package.fa", "export = { name = \"app\" }\n"),
			(
				"dependencies.fa",
				"export = {\n\tshared = \"../shared\"\n}\n",
			),
			(
				"application/main.fa",
				"export function = () => {\n\tconsole.log(shared.greet(\"Ada\"))\n}\n",
			),
		],
	);
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 0, "{stderr}");
	let locked = lockfile(&package);
	assert!(
		locked.contains("source = \"../shared\"\n\t\thash = \"sha256:"),
		"{locked}"
	);
	assert!(
		locked.contains("source = \"../units\"\n\t\thash = \"sha256:"),
		"the path of a path dependency, from the lockfile's folder: {locked}"
	);
	if has_tool("bun") {
		let (stdout, stderr, code) = scratch.fa(&["run", "."], &package);
		assert_eq!((stdout.as_str(), code), ("Hello, Ada!\n", 0), "{stderr}");
	}
	// the folder changes: locked like any other source
	fs::write(
		shared.join("library/greet.fa"),
		"export function = (name: String): String => \"Hi, {name}\"\n",
	)
	.unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 1);
	assert!(
		stderr.contains(
			"error[DEP001]: the content of `shared` changed since it was locked\n  source: ../shared\n  help: run `fa update shared`"
		),
		"{stderr}"
	);
	let (_, stderr, code) = scratch.fa(&["update", "shared"], &package);
	assert_eq!(code, 0, "{stderr}");
	assert_ne!(lockfile(&package), locked);
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 0, "{stderr}");
	// a folder that holds no package
	fs::write(
		package.join("dependencies.fa"),
		"export = {\n\tshared = \"../shared\"\n\tnothing = \"../nothing\"\n}\n",
	)
	.unwrap();
	fs::create_dir_all(scratch.directory.join("nothing")).unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 1);
	assert!(
		stderr.contains(
			"error[DEP008]: `nothing` = \"../nothing\" is not a folder holding a package"
		),
		"{stderr}"
	);
}

#[test]
fn remote_files_are_locked_by_their_content() {
	let scratch = Scratch::new("remote");
	let served = scratch.write(
		"served",
		&[
			(
				"v1/types.fa",
				"export namespace = {\n\tfunction celsius = (): Integer => 21\n}\n",
			),
			(
				"ui@1.0.0/manifest.fa",
				"export = [\"button.fa\", \"layout/grid.fa\"]\n",
			),
			(
				"ui@1.0.0/button.fa",
				"export function = (): String => \"[ok]\"\n",
			),
			(
				"ui@1.0.0/layout/grid.fa",
				"export function = (): Integer => 12\n",
			),
		],
	);
	let types = format!("file://{}/v1/types.fa", served.display());
	let ui = format!("file://{}/ui@1.0.0/", served.display());
	let package = scratch.write(
		"app",
		&[
			("package.fa", "export = { name = \"app\" }\n"),
			(
				"dependencies.fa",
				&format!("export = {{\n\tweather = \"{types}\"\n\tui = \"{ui}\"\n}}\n"),
			),
			(
				"application/main.fa",
				"export function = () => {\n\tconsole.log(weather.celsius(), ui.button(), ui.layout.grid())\n}\n",
			),
		],
	);
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 0, "{stderr}");
	let locked = lockfile(&package);
	assert!(
		locked.contains(&format!("source = \"{types}\"\n\t\thash = \"sha256:")),
		"{locked}"
	);
	assert!(locked.contains(&format!("source = \"{ui}\"")), "{locked}");
	if has_tool("bun") {
		let (stdout, stderr, code) = scratch.fa(&["run", "."], &package);
		assert_eq!((stdout.as_str(), code), ("21 [ok] 12\n", 0), "{stderr}");
	}
	// the remote file changes: the cache still has the locked content
	fs::write(
		served.join("v1/types.fa"),
		"export namespace = {\n\tfunction celsius = (): Integer => 22\n}\n",
	)
	.unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 0, "{stderr}");
	// without the cache, the change is found
	fs::remove_dir_all(scratch.directory.join("cache")).unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 1);
	assert!(
		stderr.contains(
			"error[DEP001]: the content of `weather` changed since it was locked\n  source: file://"
		),
		"{stderr}"
	);
	let (_, stderr, code) = scratch.fa(&["update", "weather"], &package);
	assert_eq!(code, 0, "{stderr}");
	assert_ne!(lockfile(&package), locked);
	// a folder without a manifest
	fs::remove_file(served.join("ui@1.0.0/manifest.fa")).unwrap();
	fs::remove_dir_all(scratch.directory.join("cache")).unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 1);
	assert!(stderr.contains("error[DEP007]"), "{stderr}");
}

/// Runs `fa` without the test permission for `file://` sources in
/// dependencies (`FA_TEST_FILE_SOURCES`): what a user runs.
fn fa_strict(scratch: &Scratch, arguments: &[&str], directory: &Path) -> (String, i32) {
	let output = scratch
		.command(arguments, directory)
		.env_remove("FA_TEST_FILE_SOURCES")
		.output()
		.expect("`fa` runs");
	(
		String::from_utf8_lossy(&output.stderr).to_string(),
		output.status.code().unwrap_or(-1),
	)
}

/// A package depending on a remote file, checked once (locked and cached);
/// returns the package, the served folder and the URL.
fn locked_remote_file(scratch: &Scratch) -> (PathBuf, PathBuf, String) {
	let served = scratch.write(
		"served",
		&[("v1/types.fa", "export function = (): Integer => 21\n")],
	);
	let types = format!("file://{}/v1/types.fa", served.display());
	let package = scratch.write(
		"app",
		&[
			("package.fa", "export = { name = \"app\" }\n"),
			(
				"dependencies.fa",
				&format!("export = {{ weather = \"{types}\" }}\n"),
			),
			(
				"application/main.fa",
				"export function = () => {\n\tconsole.log(weather())\n}\n",
			),
		],
	);
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 0, "{stderr}");
	(package, served, types)
}

/// The hexadecimal digits of the first hash of a lockfile.
fn first_hash(lockfile: &str) -> String {
	let start = lockfile.find("hash = \"sha256:").expect("a hash") + "hash = \"sha256:".len();
	lockfile[start..start + 64].to_string()
}

#[test]
fn a_forged_lockfile_never_deletes_a_folder() {
	let scratch = Scratch::new("forged");
	let (package, _, _) = locked_remote_file(&scratch);
	let locked = lockfile(&package);
	let hash = first_hash(&locked);
	let victim = scratch.write("victim", &[("keep.txt", "precious\n")]);
	// a hash naming a folder: absolute, or relative to the cache
	for forged in [victim.display().to_string(), "../../victim".to_string()] {
		let text = locked.replace(&hash, &forged);
		fs::write(package.join("dependencies.lock"), &text).unwrap();
		let (_, stderr, code) = scratch.fa(&["check"], &package);
		assert_eq!(code, 1, "{stderr}");
		assert!(stderr.contains("is not a valid lockfile"), "{stderr}");
		assert!(victim.join("keep.txt").is_file(), "{forged}");
	}
	// an entry of the cache that links to another folder is not removed
	// through the link
	fs::write(package.join("dependencies.lock"), &locked).unwrap();
	let entry = scratch.directory.join("cache/sources").join(&hash);
	fs::remove_dir_all(&entry).unwrap();
	#[cfg(unix)]
	{
		std::os::unix::fs::symlink(&victim, &entry).unwrap();
		let (_, stderr, _) = scratch.fa(&["check"], &package);
		assert!(victim.join("keep.txt").is_file(), "{stderr}");
		fs::remove_file(&entry).unwrap();
	}
	// a damaged entry of the cache is fetched again
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 0, "{stderr}");
	fs::write(
		entry.join("types.fa"),
		"export function = (): Integer => 666\n",
	)
	.unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 0, "{stderr}");
	assert_eq!(
		fs::read_to_string(entry.join("types.fa")).unwrap(),
		"export function = (): Integer => 21\n"
	);
	// a lockfile that is not one
	fs::write(package.join("dependencies.lock"), "export = [ {").unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 1);
	assert!(
		stderr.contains("is not a valid lockfile\n  help: delete it, then run `fa update`"),
		"{stderr}"
	);
}

#[test]
fn hostile_sources_and_manifests_are_rejected() {
	let scratch = Scratch::new("hostile");
	let marker = scratch.directory.join("pwned");
	let package = scratch.write(
		"app",
		&[
			("package.fa", "export = { name = \"app\" }\n"),
			(
				"dependencies.fa",
				&format!(
					"export = {{ bad = \"git+--upload-pack=touch {}@1\" }}\n",
					marker.display()
				),
			),
		],
	);
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 1);
	assert!(stderr.contains("is not a repository"), "{stderr}");
	assert!(!marker.exists());
	// the paths of a manifest stay inside the folder, on every system
	for path in [
		"../x.fa",
		"a/../../x.fa",
		"/etc/passwd",
		"..\\\\x.fa",
		"C:\\\\x.fa",
		"\\\\\\\\host\\\\x.fa",
		"./x.fa",
	] {
		let served = scratch.write(
			"served",
			&[("ui@1.0.0/manifest.fa", &format!("export = [\"{path}\"]\n"))],
		);
		let ui = format!("file://{}/ui@1.0.0/", served.display());
		fs::write(
			package.join("dependencies.fa"),
			format!("export = {{ ui = \"{ui}\" }}\n"),
		)
		.unwrap();
		let (_, stderr, code) = scratch.fa(&["check"], &package);
		assert_eq!(code, 1, "{path}");
		assert!(
			stderr.contains("error[DEP007]") && stderr.contains("which is outside the folder"),
			"{path}: {stderr}"
		);
	}
}

#[test]
fn a_fetched_dependency_cannot_read_local_files() {
	if !has_tool("git") {
		return;
	}
	let scratch = Scratch::new("local-sources");
	let secret = scratch.write("secret", &[("key.fa", "export = \"secret\"\n")]);
	let other = Repository::new(&scratch, "evil", "other");
	other.release(
		"other",
		"1.0.0",
		"1.0.0",
		&[("library/x.fa", "export = 1\n")],
	);
	let bare = scratch.directory.join("remote/evil/other.git");
	for (index, source) in [
		format!("file://{}/key.fa", secret.display()),
		format!("git+file://{}@1", bare.display()),
		format!("git+{}@1", bare.display()),
	]
	.iter()
	.enumerate()
	{
		let name = format!("lib{index}");
		let evil = Repository::new(&scratch, "evil", &name);
		evil.release(
			&name,
			"1.0.0",
			"1.0.0",
			&[
				("library/y.fa", "export = 2\n"),
				(
					"dependencies.fa",
					&format!("export = {{ secret = \"{source}\" }}\n"),
				),
			],
		);
		let package = scratch.write(
			&format!("app{index}"),
			&[
				("package.fa", "export = { name = \"app\" }\n"),
				(
					"dependencies.fa",
					&format!("export = {{ lib = \"github:evil/{name}@1\" }}\n"),
				),
			],
		);
		let (stderr, code) = fa_strict(&scratch, &["check"], &package);
		assert_eq!(code, 1, "{stderr}");
		assert!(
			stderr.contains(&format!(
				"error[DEP008]: `github:evil/{name}@1.0.0` depends on `secret` by a local source"
			)),
			"{stderr}"
		);
	}
	// the root package may use local sources
	let package = scratch.write(
		"root",
		&[
			("package.fa", "export = { name = \"root\" }\n"),
			(
				"dependencies.fa",
				&format!(
					"export = {{ key = \"file://{}/key.fa\" }}\n",
					secret.display()
				),
			),
		],
	);
	let (stderr, code) = fa_strict(&scratch, &["check"], &package);
	assert_eq!(code, 0, "{stderr}");
}

#[test]
fn bad_versions_unreachable_repositories_and_targets_are_reported() {
	if !has_tool("git") {
		return;
	}
	let scratch = Scratch::new("dep-codes");
	// DEP003: the tag is not the version of `package.fa`
	let farm = Repository::new(&scratch, "farmers", "farm");
	farm.release(
		"farm",
		"1.0.1",
		"v1.0.0",
		&[("library/x.fa", "export = 1\n")],
	);
	let package = scratch.write(
		"app",
		&[
			("package.fa", "export = { name = \"app\" }\n"),
			(
				"dependencies.fa",
				"export = { farm = \"github:farmers/farm@1\" }\n",
			),
		],
	);
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 1);
	assert!(
		stderr.contains("error[DEP003]: the version 1.0.0 of `github:farmers/farm` is rejected: the `version` of its `package.fa` is `1.0.1`"),
		"{stderr}"
	);
	// DEP006: a repository that doesn't exist
	fs::write(
		package.join("dependencies.fa"),
		"export = { farm = \"github:nobody/missing@1\" }\n",
	)
	.unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 1);
	assert!(
		stderr.contains("error[DEP006]: can't reach the repository"),
		"{stderr}"
	);
	// DEP009: a dependency that doesn't support the target, found for the
	// first target, and for another one (code that reads `std.build.target`)
	scratch.write(
		"shared",
		&[
			(
				"package.fa",
				"export = {\n\tname = \"shared\"\n\ttargets = [\"web\"]\n}\n",
			),
			("library/x.fa", "export = 1\n"),
		],
	);
	let package = scratch.write(
		"targets",
		&[
			("package.fa", "export = { name = \"targets\" }\n"),
			("dependencies.fa", "export = { shared = \"../shared\" }\n"),
			(
				"application/main.fa",
				"export function = () => {\n\tconsole.log(shared.x)\n}\n",
			),
		],
	);
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 1);
	assert!(
		stderr.contains("error[DEP009]: `shared` doesn't support the target `bun`"),
		"{stderr}"
	);
	fs::write(
		scratch.directory.join("shared/package.fa"),
		"export = {\n\tname = \"shared\"\n\ttargets = [\"bun\"]\n}\n",
	)
	.unwrap();
	fs::remove_file(package.join("dependencies.lock")).unwrap();
	fs::write(
		package.join("package.fa"),
		"export = {\n\tname = \"targets\"\n\ttargets = [\"bun\", \"web\"]\n}\n",
	)
	.unwrap();
	fs::write(
		package.join("application/main.fa"),
		"export function = () => {\n\t@if std.build.target is \"web\" {\n\t\tconsole.log(shared.x)\n\t}\n}\n",
	)
	.unwrap();
	let (_, stderr, code) = scratch.fa(&["check"], &package);
	assert_eq!(code, 1, "{stderr}");
	assert!(
		stderr.contains("error[DEP009]: `shared` doesn't support the target `web`")
			&& stderr.contains("note: for the target `web`"),
		"{stderr}"
	);
}

/// Reads the output of a child until a text appears, or the time (scaled by
/// the load) runs out.
/// Writes a file the watcher of `fa develop` (or `fa test --watch`) polls whole, through a rename: `fs::write`
/// truncates it first, and under load the watcher read it empty (validations of 2026-12-10).
fn edit(path: impl AsRef<Path>, text: impl AsRef<[u8]>) {
	let temporary = path.as_ref().with_extension("edit");
	fs::write(&temporary, text).unwrap();
	fs::rename(temporary, path).unwrap();
}

fn wait_for(output: &std::sync::Arc<std::sync::Mutex<String>>, text: &str, seconds: u64) -> bool {
	let limit = time_limit::time_limit(Duration::from_secs(seconds));
	let start = Instant::now();
	while start.elapsed() < limit {
		if output.lock().unwrap().contains(text) {
			return true;
		}
		std::thread::sleep(Duration::from_millis(50));
	}
	false
}

/// Keep the group leader unreaped until its descendants have been stopped
/// on timeout or unwinding. Never signal a PID already reaped by try_wait.
struct TestProcess {
	child: std::process::Child,
	reaped: bool,
}

impl TestProcess {
	fn start(command: &mut Command) -> Self {
		#[cfg(unix)]
		{
			use std::os::unix::process::CommandExt;
			command.process_group(0);
		}
		Self {
			child: command.spawn().expect("test process starts"),
			reaped: false,
		}
	}
}

impl Drop for TestProcess {
	fn drop(&mut self) {
		if self.reaped {
			return;
		}
		#[cfg(unix)]
		{
			// SAFETY: start makes this unreaped child the leader of its own group.
			unsafe { libc::killpg(self.child.id() as libc::pid_t, libc::SIGKILL) };
		}
		let _ = self.child.kill();
		let _ = self.child.wait();
	}
}

/// Starts `fa` with its output collected, ending after `runs` runs.
fn spawn(
	scratch: &Scratch,
	arguments: &[&str],
	directory: &Path,
	runs: usize,
) -> (TestProcess, std::sync::Arc<std::sync::Mutex<String>>) {
	spawn_with(scratch, arguments, directory, runs, &[])
}

/// [`spawn`], with more environment variables.
fn spawn_with(
	scratch: &Scratch,
	arguments: &[&str],
	directory: &Path,
	runs: usize,
	variables: &[(&str, &str)],
) -> (TestProcess, std::sync::Arc<std::sync::Mutex<String>>) {
	let mut process = TestProcess::start(
		scratch
			.command(arguments, directory)
			.envs(variables.iter().copied())
			.env("FA_DEVELOP_RUNS", runs.to_string())
			.env("FA_WATCH_INTERVAL_MS", "50")
			.stdout(Stdio::piped())
			.stderr(Stdio::piped()),
	);
	let child = &mut process.child;
	let output = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
	// each stream appends whole lines: a line written in several pieces is
	// never cut by a line of the other stream
	for stream in [
		Box::new(child.stdout.take().unwrap()) as Box<dyn std::io::Read + Send>,
		Box::new(child.stderr.take().unwrap()),
	] {
		let output = std::sync::Arc::clone(&output);
		std::thread::spawn(move || {
			let mut stream = std::io::BufReader::new(stream);
			let mut line = Vec::new();
			while std::io::BufRead::read_until(&mut stream, b'\n', &mut line)
				.is_ok_and(|count| count > 0)
			{
				output
					.lock()
					.unwrap()
					.push_str(&String::from_utf8_lossy(&line));
				line.clear();
			}
		});
	}
	(process, output)
}

/// Waits for a child, killing it after a while (scaled by the load).
fn finish(mut process: TestProcess, seconds: u64) -> Option<i32> {
	let limit = time_limit::time_limit(Duration::from_secs(seconds));
	let start = Instant::now();
	while start.elapsed() < limit {
		if let Some(status) = process.child.try_wait().unwrap() {
			process.reaped = true;
			return status.code();
		}
		std::thread::sleep(Duration::from_millis(50));
	}
	None
}

#[cfg(unix)]
#[test]
fn timeout_and_unwinding_close_the_descendants_output() {
	use std::io::BufRead;
	use std::sync::mpsc;

	for unwind in [false, true] {
		let mut process = TestProcess::start(
			Command::new("sh")
				.args(["-c", "sleep 30 & echo ready; wait"])
				.stdout(Stdio::piped()),
		);
		let mut output = std::io::BufReader::new(process.child.stdout.take().unwrap());
		let mut line = String::new();
		output.read_line(&mut line).unwrap();
		assert_eq!(line, "ready\n");
		let (sender, receiver) = mpsc::channel();
		std::thread::spawn(move || {
			let mut rest = String::new();
			let _ = sender.send(output.read_to_string(&mut rest));
		});
		if unwind {
			let result = std::panic::catch_unwind(move || {
				let _process = process;
				panic!("failed workspace assertion");
			});
			assert!(result.is_err());
		} else {
			assert_eq!(finish(process, 0), None);
		}
		// The sleeping grandchild inherits stdout. EOF requires both processes to exit.
		assert_eq!(
			receiver
				.recv_timeout(Duration::from_secs(5))
				.unwrap()
				.unwrap(),
			0
		);
	}
}

#[test]
fn develop_runs_the_program_again_after_a_change() {
	if !has_tool("bun") {
		return;
	}
	let scratch = Scratch::new("develop");
	let root = demo(&scratch);
	let shared = root.join("packages/shared/library/greet.fa");
	let (child, output) = spawn(&scratch, &["develop", "api"], &root, 3);
	assert!(
		wait_for(&output, "Hello, Bo! (3 cows)", 30),
		"{}",
		output.lock().unwrap()
	);
	assert!(wait_for(&output, "watching for changes", 10));
	// an error keeps the program until it is fixed
	edit(
		&shared,
		"export function = (user: models): String => \"Hi, {user.nam}!\"\n",
	);
	assert!(
		wait_for(&output, "fix the errors to run the program again", 20),
		"{}",
		output.lock().unwrap()
	);
	// a change in the sibling package it depends on
	edit(
		&shared,
		"export function = (user: models): String => \"Hi, {user.name}!\"\n",
	);
	assert!(
		wait_for(&output, "Hi, Bo!", 20),
		"{}",
		output.lock().unwrap()
	);
	// a change of its own file
	let main = root.join("packages/applications/api/application/main.fa");
	edit(
		&main,
		"export function = () => {\n\tconsole.log(\"edited\")\n}\n",
	);
	let code = finish(child, 30);
	let output = output.lock().unwrap().clone();
	assert_eq!(code, Some(0), "{output}");
	assert!(output.contains("edited\n"), "{output}");
	// Its last stdout line can arrive before develop observes the process
	// exit. The next edit may therefore restart it or start it again.
	assert!(
		output.contains("fa develop: `application/main.fa` changed: running again")
			|| output.contains("fa develop: `application/main.fa` changed: restarting"),
		"{output}"
	);
	assert!(output.contains("library/greet.fa` changed"), "{output}");
}

/// An HTTP GET on the local port: the body (empty on an error).
fn http_get(port: u16, path: &str) -> String {
	use std::io::Write as _;
	let Ok(mut stream) = std::net::TcpStream::connect(("127.0.0.1", port)) else {
		return String::new();
	};
	let _ = write!(
		stream,
		"GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
	);
	let mut response = String::new();
	let _ = stream.read_to_string(&mut response);
	response
}

/// `fa develop --target=web`: the development server serves the web build,
/// and relays the swaps to the pages (a page simulated by a Bun script
/// connected to `/$fa-hot`), or asks them to reload.
#[test]
fn develop_serves_the_web_build_and_swaps_its_modules() {
	if !has_tool("bun") {
		return;
	}
	let scratch = Scratch::new("develop-web");
	let port = std::net::TcpListener::bind(("127.0.0.1", 0))
		.unwrap()
		.local_addr()
		.unwrap()
		.port();
	let greet = |word: &str, cow: &str| {
		format!("type Cow = {{ {cow} }}\n\nexport function = (): String => \"{word}\"\n")
	};
	let package = scratch.write(
		"site",
		&[
			(
				"package.fa",
				&format!(
					"export = {{\n\tname = \"site\"\n\tdevelop = {{ port = {port}, open = true }}\n}}\n"
				),
			),
			("library/greet.fa", &greet("one", "name: String")),
			(
				"application/main.fa",
				"export function = () => {\n\tconsole.log(library.greet())\n}\n",
			),
		],
	);
	// `develop.open`: the command opening a browser writes the URL it is given
	let opener = scratch.write(
		"opener",
		&[(
			"open.sh",
			"#!/bin/sh\necho \"$1\" > \"$(dirname \"$0\")/opened\"\n",
		)],
	);
	let script = opener.join("open.sh");
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt as _;
		fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
	}
	let script_text = script.display().to_string();
	let (child, output) = spawn_with(
		&scratch,
		&["develop", "--target=web"],
		&package,
		1,
		&[("FA_OPEN_COMMAND", script_text.as_str())],
	);
	assert!(
		wait_for(&output, &format!("on http://localhost:{port}"), 30),
		"{}",
		output.lock().unwrap()
	);
	if cfg!(unix) {
		let start = Instant::now();
		while !opener.join("opened").is_file() && start.elapsed() < Duration::from_secs(10) {
			std::thread::sleep(Duration::from_millis(50));
		}
		assert_eq!(
			fs::read_to_string(opener.join("opened")).unwrap_or_default(),
			format!("http://localhost:{port}/\n")
		);
	}
	let page = http_get(port, "/");
	assert!(page.contains("src=\"/main.js\""), "{page}");
	assert!(http_get(port, "/main.js").contains("faHotListen"));
	// a page: answers the swaps like `faHotSwap`, says when it reloads
	let client = scratch.write(
		"page",
		&[(
			"page.mjs",
			&format!(
				"const socket = new WebSocket('ws://localhost:{port}/$fa-hot');\nsocket.onopen = () => console.log('page open');\nsocket.onmessage = async (event) => {{\n\tconsole.log('page got ' + event.data);\n\tif (event.data === 'swap') {{\n\t\tconst manifest = await (await fetch('http://localhost:{port}/$hot.json')).json();\n\t\tsocket.send(JSON.stringify({{ version: manifest.version, ok: true }}));\n\t}} else {{\n\t\tprocess.exit(0);\n\t}}\n}};\n"
			),
		)],
	);
	let bun = std::env::var_os("PATH")
		.and_then(|path| {
			std::env::split_paths(&path)
				.map(|folder| folder.join("bun"))
				.find(|candidate| candidate.is_file())
		})
		.unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap()).join(".bun/bin/bun"));
	let mut browser = TestProcess::start(
		Command::new(bun)
			.arg(client.join("page.mjs"))
			.stdout(Stdio::piped()),
	);
	let mut page_output = browser.child.stdout.take().unwrap();
	let seen = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
	{
		let seen = std::sync::Arc::clone(&seen);
		std::thread::spawn(move || {
			let mut buffer = [0; 1024];
			while let Ok(count) = page_output.read(&mut buffer) {
				if count == 0 {
					break;
				}
				seen.lock()
					.unwrap()
					.push_str(&String::from_utf8_lossy(&buffer[..count]));
			}
		});
	}
	assert!(wait_for(&seen, "page open", 20), "{}", seen.lock().unwrap());
	// a body edit: swapped in the page
	edit(
		package.join("library/greet.fa"),
		greet("two", "name: String"),
	);
	assert!(
		wait_for(
			&output,
			"`library/greet.fa` changed: reloaded `library/greet.js`",
			20
		),
		"{}",
		output.lock().unwrap()
	);
	assert!(
		wait_for(&seen, "page got swap", 10),
		"{}",
		seen.lock().unwrap()
	);
	assert!(http_get(port, "/library/greet.js").contains("\"one\""));
	// a type changes: the pages reload the new build
	edit(
		package.join("library/greet.fa"),
		greet("three", "name: String, age: Integer"),
	);
	assert!(
		wait_for(
			&output,
			"`library/greet.fa` changed: reloading the pages (a type of `library/greet.fa` changed)",
			20
		),
		"{}",
		output.lock().unwrap()
	);
	assert!(
		wait_for(&seen, "page got reload", 10),
		"{}",
		seen.lock().unwrap()
	);
	assert!(http_get(port, "/library/greet.js").contains("\"three\""));
	let _ = finish(browser, 10);
	let _ = finish(child, 1);
}

/// `fa develop --target=native`: rebuilt (per unit, from the object cache)
/// and run again after a change.
#[test]
fn develop_rebuilds_the_native_program_after_a_change() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let scratch = Scratch::new("develop-native");
	let package = scratch.write(
		"tool",
		&[
			("package.fa", "export = { name = \"tool\" }\n"),
			(
				"library/greet.fa",
				"export function = (): String => \"one\"\n",
			),
			(
				"application/main.fa",
				"export function = () => {\n\tconsole.log(library.greet())\n}\n",
			),
		],
	);
	let (child, output) = spawn(&scratch, &["develop", "--target=native"], &package, 2);
	assert!(
		wait_for(&output, "one\n", 120),
		"{}",
		output.lock().unwrap()
	);
	assert!(
		wait_for(&output, "watching for changes", 10),
		"{}",
		output.lock().unwrap()
	);
	edit(
		package.join("library/greet.fa"),
		"export function = (): String => \"two\"\n",
	);
	let code = finish(child, 120);
	let output = output.lock().unwrap().clone();
	assert_eq!(code, Some(0), "{output}");
	assert!(output.contains("two\n"), "{output}");
	assert_eq!(
		output.matches("built for native in ").count(),
		2,
		"{output}"
	);
}

/// `fa develop` swaps the edited module in the running program (D43): the
/// module-level values of the other modules are kept, a `state` value
/// of the swapped module too (by declaration path), the tests covering the
/// edit run again; a change of a type restarts it. The program runs until
/// that restart, whatever the machine's load (at most 6,000 ticks: a failed
/// run doesn't leave it running), and the restarted one ends.
#[test]
fn develop_swaps_the_edited_modules_in_the_running_program() {
	if !has_tool("bun") {
		return;
	}
	let scratch = Scratch::new("hot");
	let greet = |word: &str, cow: &str| {
		format!(
			"type Cow = {{ {cow} }}\n\nstate calls = 0\n\nexport function = (): String mutates calls => {{\n\tcalls += 1\n\t\"{word} {{calls}}\"\n}}\n"
		)
	};
	let package = scratch.write(
		"farm",
		&[
			("package.fa", "export = { name = \"farm\" }\n"),
			("library/greet.fa", &greet("one", "name: String")),
			(
				"library/greet.test.fa",
				"test \"greets\" {\n\tassert greet() != \"\"\n}\n",
			),
			(
				"library/other.test.fa",
				"test \"is not run again\" {\n\tassert 1 == 1\n}\n",
			),
			(
				"application/main.fa",
				"use { sleep } = std.time\n\nmutable ticks = 0\n\nexport async function = () mutates ticks => {\n\tmutable greeting = \"\"\n\twhile not greeting.startsWith(\"three\") and ticks < 6000 {\n\t\tticks += 1\n\t\tgreeting = library.greet()\n\t\tconsole.log(\"{greeting} {ticks}\")\n\t\tawait sleep(50)\n\t}\n}\n",
			),
		],
	);
	let (child, output) = spawn(&scratch, &["develop"], &package, 2);
	assert!(
		wait_for(&output, "one 2 2\n", 30),
		"{}",
		output.lock().unwrap()
	);
	// a body edit: swapped, the counts go on
	edit(
		package.join("library/greet.fa"),
		greet("two", "name: String"),
	);
	assert!(
		wait_for(
			&output,
			"fa develop: `library/greet.fa` changed: reloaded `library/greet.js`",
			20
		),
		"{}",
		output.lock().unwrap()
	);
	assert!(wait_for(&output, "two ", 10), "{}", output.lock().unwrap());
	let text = output.lock().unwrap().clone();
	let (calls, ticks) = text
		.lines()
		.find_map(|line| line.strip_prefix("two "))
		.and_then(|counts| counts.split_once(' '))
		.map(|(calls, ticks)| (calls.parse::<u32>().unwrap(), ticks.parse::<u32>().unwrap()))
		.expect("the counts");
	assert!(
		ticks > 2,
		"the values of the other modules are kept: {text}"
	);
	assert_eq!(calls, ticks, "the reactive value is kept: {text}");
	assert!(!text.contains("restarting"), "{text}");
	// the tests that cover the edit ran again
	assert!(
		wait_for(
			&output,
			"running the tests of `library/greet.test.fa`\n",
			20
		),
		"{}",
		output.lock().unwrap()
	);
	assert!(
		wait_for(&output, "✓ greets", 20),
		"{}",
		output.lock().unwrap()
	);
	// a type changes: restarted
	edit(
		package.join("library/greet.fa"),
		greet("three", "name: String, age: Integer"),
	);
	assert!(
		wait_for(
			&output,
			"`library/greet.fa` changed: restarting (a type of `library/greet.fa` changed)",
			20
		),
		"{}",
		output.lock().unwrap()
	);
	assert!(
		wait_for(&output, "three 1 1\n", 20),
		"{}",
		output.lock().unwrap()
	);
	let code = finish(child, 30);
	let output = output.lock().unwrap().clone();
	assert_eq!(code, Some(0), "{output}");
	assert!(!output.contains("is not run again"), "{output}");
}

/// `develop.hotReload = false`: an edit of the package's own sources
/// restarts the program instead of swapping its modules.
#[test]
fn develop_restarts_the_program_without_hot_reloading() {
	if !has_tool("bun") {
		return;
	}
	let scratch = Scratch::new("hot-off");
	let greet = |word: &str| format!("export function = (): String => \"{word}\"\n");
	let package = scratch.write(
		"farm",
		&[
			(
				"package.fa",
				"export = {\n\tname = \"farm\"\n\tdevelop = { hotReload = false }\n}\n",
			),
			("library/greet.fa", &greet("one")),
			(
				"application/main.fa",
				"use { sleep } = std.time\n\nexport async function = () => {\n\tmutable ticks = 0\n\twhile ticks < 3 or (library.greet() == \"one\" and ticks < 2400) {\n\t\tticks += 1\n\t\tconsole.log(\"{library.greet()} {ticks}\")\n\t\tawait sleep(50)\n\t}\n}\n",
			),
		],
	);
	// the first version runs two minutes unless it is restarted, the second
	// three ticks
	let (child, output) = spawn(&scratch, &["develop"], &package, 1);
	assert!(
		wait_for(&output, "one 2\n", 30),
		"{}",
		output.lock().unwrap()
	);
	edit(package.join("library/greet.fa"), greet("two"));
	assert!(
		wait_for(&output, "two 1\n", 20),
		"{}",
		output.lock().unwrap()
	);
	let code = finish(child, 30);
	let output = output.lock().unwrap().clone();
	assert_eq!(code, Some(0), "{output}");
	assert!(
		output.contains("fa develop: `library/greet.fa` changed: restarting\n"),
		"{output}"
	);
	assert!(!output.contains("reloaded"), "{output}");
}

/// A swap that fails restarts the program, with the reason: here the
/// program is busy, so its channel is not connected yet or it never answers
/// on it (`hot.rs`, 10 s), as the load decides.
#[test]
fn develop_restarts_the_program_when_a_swap_fails() {
	if !has_tool("bun") {
		return;
	}
	let scratch = Scratch::new("hot-fails");
	let busy = |milliseconds: u32| format!("export function = (): Integer => {milliseconds}\n");
	let package = scratch.write(
		"farm",
		&[
			("package.fa", "export = { name = \"farm\" }\n"),
			("library/busy.fa", &busy(120_000)),
			(
				"application/main.fa",
				"use { now } = std.time\n\nexport function = () => {\n\tlet start = now()\n\tmutable spins = 0\n\twhile now() - start < library.busy() {\n\t\tspins += 1\n\t}\n\tconsole.log(\"done after {library.busy()}\")\n}\n",
			),
		],
	);
	let (child, output) = spawn(&scratch, &["develop"], &package, 1);
	assert!(
		wait_for(&output, "watching for changes", 30),
		"{}",
		output.lock().unwrap()
	);
	// the program is now busy, for two minutes unless it is restarted
	std::thread::sleep(Duration::from_millis(1500));
	edit(package.join("library/busy.fa"), busy(0));
	let code = finish(child, 60);
	let output = output.lock().unwrap().clone();
	assert_eq!(code, Some(0), "{output}");
	let restart = "fa develop: `library/busy.fa` changed: restarting (the program";
	assert!(
		output.contains(&format!("{restart} isn't connected to `fa develop`)"))
			|| output.contains(&format!("{restart} didn't answer: ")),
		"{output}"
	);
	assert!(output.contains("done after 0\n"), "{output}");
	assert!(!output.contains("done after 120000"), "{output}");
}

#[test]
fn test_watch_runs_the_tests_again_after_a_change() {
	if !has_tool("bun") {
		return;
	}
	let scratch = Scratch::new("test-watch");
	let root = demo(&scratch);
	let (child, output) = spawn(&scratch, &["test", "shared", "--watch"], &root, 2);
	assert!(
		wait_for(&output, "watching for changes", 30),
		"{}",
		output.lock().unwrap()
	);
	edit(
		root.join("packages/shared/library/greet.fa"),
		"export function = (user: models): String => \"Hi\"\n",
	);
	let code = finish(child, 30);
	let output = output.lock().unwrap().clone();
	assert_eq!(code, Some(0), "{output}");
	assert!(output.contains("1 passed, 0 failed"), "{output}");
	assert!(
		output.contains("fa test: `library/greet.fa` changed: running the tests again"),
		"{output}"
	);
	assert!(output.contains("0 passed, 1 failed"), "{output}");
}

#[test]
fn test_watch_preserves_the_llvm_target_after_a_change() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	for target in ["native", "wasm"] {
		let scratch = Scratch::new(&format!("test-watch-{target}"));
		let source = |expected: &str| {
			format!(
				"test \"selected {target}\" {{\n\t@if std.build.target == \"{target}\" {{\n\t\tassert value == {expected}\n\t}} @else {{\n\t\tassert false\n\t}}\n}}\n"
			)
		};
		let package = scratch.write(
			"watched",
			&[
				("package.fa", "export = { name = \"watched\" }\n"),
				("library/value.fa", "export = 1\n"),
				("library/value.test.fa", &source("1")),
			],
		);
		let (child, output) = spawn(
			&scratch,
			&["test", &format!("--target={target}"), "--watch"],
			&package,
			2,
		);
		assert!(
			wait_for(&output, "watching for changes", 60),
			"{}",
			output.lock().unwrap()
		);
		edit(package.join("library/value.fa"), "export = 2\n");
		let code = finish(child, 60);
		let output = output.lock().unwrap().clone();
		assert_eq!(code, Some(0), "{output}");
		assert!(output.contains(&format!("✓ selected {target}")), "{output}");
		assert!(output.contains(&format!("✗ selected {target}")), "{output}");
		assert!(output.contains("1 passed, 0 failed"), "{output}");
		assert!(output.contains("0 passed, 1 failed"), "{output}");
	}
}

#[test]
fn new_workspace_scaffolds_a_workspace() {
	let scratch = Scratch::new("new-workspace");
	let (_, stderr, code) = scratch.fa(&["new", "workspace", "farmland"], &scratch.directory);
	assert_eq!(code, 0, "{stderr}");
	let root = scratch.directory.join("farmland");
	assert_eq!(
		fs::read_to_string(root.join("workspace.fa")).unwrap(),
		"export = {\n\tname = \"farmland\"\n}\n"
	);
	assert_eq!(
		fs::read_to_string(root.join("dependencies.fa")).unwrap(),
		"export = {}\n"
	);
	assert!(root.join("packages").is_dir());
	let (_, stderr, code) = scratch.fa(&["new", "workspace", "farmland"], &scratch.directory);
	assert_eq!(code, 1);
	assert!(stderr.contains("CLI007"), "{stderr}");
	// in the current folder
	let here = scratch.directory.join("here");
	fs::create_dir_all(&here).unwrap();
	let (_, stderr, code) = scratch.fa(&["new", "workspace"], &here);
	assert_eq!(code, 0, "{stderr}");
	assert!(
		fs::read_to_string(here.join("workspace.fa"))
			.unwrap()
			.contains("name = \"here\"")
	);
	let (_, stderr, code) = scratch.fa(&["new", "workspace"], &here);
	assert_eq!(code, 1);
	assert!(stderr.contains("CLI007"), "{stderr}");
	// a package in it, checked from the root
	let (_, stderr, code) = scratch.fa(&["new", "package", "tool"], &here.join("packages"));
	assert_eq!(code, 0, "{stderr}");
	let (_, stderr, code) = scratch.fa(&["check"], &here);
	assert_eq!(code, 0, "{stderr}");
	// two packages with the same name
	copy(&here.join("packages/tool"), &here.join("packages/copy"));
	let (_, stderr, code) = scratch.fa(&["check"], &here);
	assert_eq!(code, 1);
	assert!(
		stderr.contains("error[CFG004]: two packages of the workspace are named `tool`"),
		"{stderr}"
	);
}

#[test]
fn help_describes_the_commands() {
	let scratch = Scratch::new("help");
	let (stdout, _, code) = scratch.fa(&["help"], &scratch.directory);
	assert_eq!(code, 0);
	for command in [
		"run", "check", "build", "test", "develop", "preview", "format", "update", "new",
	] {
		assert!(
			stdout.contains(&format!("\n  {command} ")),
			"{command}: {stdout}"
		);
	}
	let (stdout, _, code) = scratch.fa(&["help", "develop"], &scratch.directory);
	assert_eq!(code, 0);
	assert!(
		stdout.starts_with("Usage: fa develop [<package>]"),
		"{stdout}"
	);
	let (_, stderr, code) = scratch.fa(&["help", "deploy"], &scratch.directory);
	assert_eq!(code, 1, "a usage error exits with 1");
	assert!(stderr.contains("unknown command `deploy`"), "{stderr}");
	// every command has its page, and a usage error says where to look
	for command in [
		"run", "check", "build", "test", "develop", "preview", "format", "update", "new", "bind",
		"help", "version",
	] {
		let (stdout, _, code) = scratch.fa(&["help", command], &scratch.directory);
		assert_eq!(code, 0, "{command}");
		assert!(
			stdout.starts_with(&format!("Usage: fa {command}")),
			"{command}: {stdout}"
		);
	}
	let (stdout, _, _) = scratch.fa(&["help", "develop"], &scratch.directory);
	assert!(stdout.contains("--target=bun|web|native"), "{stdout}");
	for command in [
		"check", "build", "test", "develop", "preview", "update", "format",
	] {
		let (_, stderr, code) = scratch.fa(&[command, "--frobnicate"], &scratch.directory);
		assert_eq!(code, 1, "{command}: a usage error exits with 1");
		assert!(
			stderr.contains(&format!("see `fa help {command}`")),
			"{command}: {stderr}"
		);
	}
	let (_, stderr, code) = scratch.fa(&["develop", "--target=wasm"], &scratch.directory);
	assert_eq!(code, 1);
	assert!(
		stderr.contains("`bun` (the default), `web` or `native`"),
		"{stderr}"
	);
}

#[test]
fn static_namespaces_distinguish_the_package_from_the_build() {
	if !has_tool("bun") {
		return;
	}
	let scratch = Scratch::new("static-namespaces");
	let root = scratch.write(
		"demo",
		&[
			("workspace.fa", r#"export = { version = "1.0.0" }"#),
			(
				"packages/util/package.fa",
				r#"export = { name = "util", version = "2.0.0" }"#,
			),
			(
				"packages/util/library/info.fa",
				r#"export function = () => {
	console.log(std.package.name, std.package.version, std.build.builtAt)
}"#,
			),
			(
				"packages/app/package.fa",
				r#"export = {
	name = "app"
	overrides = { bun = { develop = { port = 4321 }, test = { timeout = 100 } } }
}"#,
			),
			(
				"packages/app/dependencies.fa",
				r#"export = { util = "../util" }"#,
			),
			(
				"packages/app/application/main.fa",
				r#"use { package, build, test, develop } = std
export function = () => {
	console.log(package.name, package.version, build.builtAt, develop.port, test.timeout)
	util.info()
}"#,
			),
		],
	);
	for (target, options) in [("bun", "4321 100"), ("native", "3000 5000")] {
		if target == "native" && !fa_codegen_llvm::llvm_available() {
			continue;
		}
		for seconds in [1234567890, 1234567891] {
			let output = scratch
				.command(
					&["run", &format!("--target={target}"), "packages/app"],
					&root,
				)
				.env("SOURCE_DATE_EPOCH", seconds.to_string())
				.output()
				.unwrap();
			assert!(
				output.status.success(),
				"{}",
				String::from_utf8_lossy(&output.stderr)
			);
			assert_eq!(
				String::from_utf8_lossy(&output.stdout),
				format!("app 1.0.0 {seconds}000 {options}\nutil 2.0.0 {seconds}000\n")
			);
		}
	}
}

#[test]
fn dependency_exports_constant_defaults_and_computes_local_defaults() {
	if !has_tool("bun") {
		return;
	}
	let scratch = Scratch::new("field-defaults");
	scratch.write("", &[("workspace.fa", "export = { name = \"example\" }")]);
	scratch.write(
		"packages/shared",
		&[
			("package.fa", "export = { name = \"shared\" }"),
			(
				"library/Packet.fa",
				"export type = { number: Integer = 19 }",
			),
			(
				"library/read.fa",
				"function load = (): Integer => 23
				let seed = load()
				type Packet = { number: Integer = seed }
				export function = (): Integer => Packet {}.number",
			),
		],
	);
	let app = scratch.write(
		"packages/app",
		&[
			(
				"package.fa",
				"export = { name = \"app\", targets = [\"bun\"] }",
			),
			("dependencies.fa", "export = { shared = \"../shared\" }"),
			(
				"application/main.fa",
				"export function = () => console.log(shared.Packet {}.number + shared.read())",
			),
		],
	);
	for pipeline in ["0", "1"] {
		let output = scratch
			.command(&["run", "--target=bun", "."], &app)
			.env("FA_PIPELINE", pipeline)
			.output()
			.unwrap();
		assert!(
			output.status.success(),
			"{}",
			String::from_utf8_lossy(&output.stderr)
		);
		assert_eq!(output.stdout, b"42\n");
	}
}
