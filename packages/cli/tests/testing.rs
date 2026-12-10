//! End-to-end tests of `fa test` (advanced brief §18.2): a focused test
//! (`test only`) on CI or on the default branch (`TEST004`), and a test
//! file that never ends (`FA_TEST_TIMEOUT`).
//!
//! Bun is found on the `PATH` or in `~/.bun/bin`; without it, the tests
//! print a message and pass.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

#[path = "../../analyzer/tests/support/time_limit.rs"]
mod time_limit;

/// The `FA_TEST_TIMEOUT` of the tests of a file that never ends: generous
/// (5 seconds scaled by the load), since only the other files' tests race
/// against it; and the time `fa test` may take with such a file in it.
fn hang_limits() -> (String, Duration) {
	let seconds = time_limit::time_limit(Duration::from_secs(5))
		.as_secs_f64()
		.ceil();
	(seconds.to_string(), Duration::from_secs_f64(seconds * 12.0))
}

/// A scratch folder of this test binary, with files.
fn scratch(name: &str, files: &[(&str, &str)]) -> PathBuf {
	let directory = Path::new(env!("CARGO_TARGET_TMPDIR"))
		.join("testing")
		.join(name);
	let _ = fs::remove_dir_all(&directory);
	for (path, text) in files {
		let path = directory.join(path);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, text).unwrap();
	}
	directory
}

/// A command run in a folder, away from the Git repository of the tests
/// (`GIT_CEILING_DIRECTORIES`) and from the user's Git configuration.
fn command(program: &str, arguments: &[&str], directory: &Path) -> Command {
	let mut command = Command::new(program);
	let scratch = directory.parent().unwrap();
	let empty = scratch.join("gitconfig");
	fs::write(&empty, "").unwrap();
	command
		.args(arguments)
		.current_dir(directory)
		.env("XDG_CACHE_HOME", scratch.join("cache"))
		.env("GIT_CEILING_DIRECTORIES", scratch)
		.env("GIT_CONFIG_GLOBAL", &empty)
		.env("GIT_CONFIG_NOSYSTEM", "1")
		.env("GIT_AUTHOR_NAME", "Fa")
		.env("GIT_AUTHOR_EMAIL", "fa@example.com")
		.env("GIT_COMMITTER_NAME", "Fa")
		.env("GIT_COMMITTER_EMAIL", "fa@example.com")
		.env_remove("CI")
		.env_remove("FA_TEST_TIMEOUT");
	command
}

/// Runs `fa` with environment variables: `(stdout, stderr, exit code)`.
fn fa(arguments: &[&str], directory: &Path, variables: &[(&str, &str)]) -> (String, String, i32) {
	let output = command(env!("CARGO_BIN_EXE_fa"), arguments, directory)
		.envs(variables.iter().copied())
		.output()
		.expect("`fa` runs");
	(
		String::from_utf8_lossy(&output.stdout).to_string(),
		String::from_utf8_lossy(&output.stderr).to_string(),
		output.status.code().unwrap_or(-1),
	)
}

unsafe extern "C" {
	fn kill(pid: std::ffi::c_int, signal: std::ffi::c_int) -> std::ffi::c_int;
}

/// [`fa`] for a run that may hang: its process group is killed after
/// `bound`, which fails the test, so that a timeout that no longer stops a
/// test file can't hang the suite.
fn fa_within(
	arguments: &[&str],
	directory: &Path,
	variables: &[(&str, &str)],
	bound: Duration,
) -> (String, String, i32) {
	use std::os::unix::process::CommandExt;
	let (stdout, stderr) = (directory.join("fa.stdout"), directory.join("fa.stderr"));
	let mut child = command(env!("CARGO_BIN_EXE_fa"), arguments, directory)
		.envs(variables.iter().copied())
		.process_group(0)
		.stdout(fs::File::create(&stdout).unwrap())
		.stderr(fs::File::create(&stderr).unwrap())
		.spawn()
		.expect("`fa` runs");
	let start = Instant::now();
	let status = loop {
		match child.try_wait().unwrap() {
			None if start.elapsed() < bound => std::thread::sleep(Duration::from_millis(50)),
			status => break status,
		}
	};
	let read = |path: &Path| fs::read_to_string(path).unwrap_or_default();
	let Some(status) = status else {
		let group = i32::try_from(child.id()).expect("a POSIX process id fits i32");
		// SAFETY: the child leads its own process group and is not reaped
		// yet, so its id names no other group.
		unsafe { kill(-group, 9) };
		let _ = child.kill();
		let _ = child.wait();
		panic!(
			"`fa` didn't end in {bound:?}: {}{}",
			read(&stdout),
			read(&stderr)
		);
	};
	(read(&stdout), read(&stderr), status.code().unwrap_or(-1))
}

/// Runs `git` in a folder: whether it succeeded.
fn git(arguments: &[&str], directory: &Path) -> bool {
	command("git", arguments, directory)
		.output()
		.is_ok_and(|output| output.status.success())
}

fn has_bun() -> bool {
	let name = if cfg!(windows) { "bun.exe" } else { "bun" };
	let found = std::env::var_os("PATH").is_some_and(|path| {
		std::env::split_paths(&path).any(|directory| directory.join(name).is_file())
	}) || std::env::var_os("HOME")
		.is_some_and(|home| PathBuf::from(home).join(".bun/bin").join(name).is_file());
	if !found {
		eprintln!("Bun is not installed: the test is skipped");
	}
	found
}

const FOCUSED: &[(&str, &str)] = &[
	("focus/package.fa", "export = { name = \"focus\" }\n"),
	(
		"focus/library/math.test.fa",
		"test only \"adds\" {\n\tassert 1 + 1 == 2\n}\n\ntest \"subtracts\" {\n\tassert 2 - 1 == 1\n}\n",
	),
];

/// `TEST004`: a `test only` fails the run on CI and on the default
/// branch, and only runs the focused test elsewhere.
#[test]
fn a_focused_test_fails_on_ci_and_on_the_default_branch() {
	if !has_bun() {
		return;
	}
	let package = scratch("focus", FOCUSED).join("focus");
	let (stdout, stderr, code) = fa(&["test"], &package, &[]);
	assert_eq!(code, 0, "{stdout}{stderr}");
	assert!(stdout.contains("1 passed, 0 failed, 1 skipped"), "{stdout}");
	let (stdout, stderr, code) = fa(&["test"], &package, &[("CI", "true")]);
	assert_eq!(code, 1, "{stdout}{stderr}");
	assert!(
		stderr.contains(
			"error[TEST004]: a `test only` would hide the other tests, and the `CI` variable is set: remove `only`"
		),
		"{stderr}"
	);
	assert!(!stdout.contains("passed"), "{stdout}");
	// the default branch of the repository (no remote: `main`)
	if !git(&["init", "--quiet"], &package) {
		eprintln!("`git` is not available: the default branch is not checked");
		return;
	}
	assert!(git(&["checkout", "--quiet", "-b", "main"], &package));
	assert!(git(
		&["commit", "--quiet", "--allow-empty", "-m", "first"],
		&package
	));
	let (_, stderr, code) = fa(&["test"], &package, &[]);
	assert_eq!(code, 1, "{stderr}");
	assert!(
		stderr.contains("error[TEST004]") && stderr.contains("`main` is the default branch"),
		"{stderr}"
	);
	// another branch
	assert!(git(
		&["checkout", "--quiet", "-b", "feature/focus"],
		&package
	));
	let (stdout, stderr, code) = fa(&["test"], &package, &[]);
	assert_eq!(code, 0, "{stdout}{stderr}");
}

/// A test file that never ends is stopped after `FA_TEST_TIMEOUT` seconds
/// and reported as failed; the other files run.
#[test]
fn a_test_file_that_never_ends_is_stopped() {
	if !has_bun() {
		return;
	}
	let hangs =
		"use { sleep } = std.time\n\ntest \"waits forever\" {\n\tloop { await sleep(60000) }\n}\n";
	let folder = scratch(
		"timeout",
		&[
			("both/package.fa", "export = { name = \"both\" }\n"),
			("both/library/hangs.test.fa", hangs),
			(
				"both/library/quick.test.fa",
				"test \"is quick\" {\n\tassert 1 == 1\n}\n",
			),
			("alone/package.fa", "export = { name = \"alone\" }\n"),
			("alone/library/hangs.test.fa", hangs),
		],
	);
	for (package, sequential) in [("both", "1"), ("both", "0"), ("alone", "1")] {
		let (seconds, bound) = hang_limits();
		let (stdout, stderr, code) = fa_within(
			&["test"],
			&folder.join(package),
			&[("FA_TEST_TIMEOUT", &seconds), ("FA_PIPELINE", sequential)],
			bound,
		);
		assert_eq!(code, 1, "{stdout}{stderr}");
		assert!(
			stdout.contains(&format!(
				"✗ library/hangs.test.fa: its tests didn't finish in {seconds} s, so they were stopped (set `FA_TEST_TIMEOUT` to give them more seconds)"
			)),
			"{package}: {stdout}{stderr}"
		);
		if package == "both" {
			assert!(stdout.contains("✓ is quick"), "{stdout}");
			assert!(stdout.contains("1 passed, 1 failed"), "{stdout}");
		}
	}
}

#[test]
fn wasm_tests_select_each_body_and_reinitialize_module_values() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let package = scratch(
		"wasm-tests",
		&[
			(
				"package.fa",
				"export = { name = \"tests\", targets = [\"wasm\"] }\n",
			),
			(
				"library/check.test.fa",
				r#"use { sleep } = std.time
mutable count = 0
test "first" {
	count += 1
	assert count == 1
}
test "second" {
	count += 1
	assert count == 1
}
test "fails" { assert 1 == 2 }
test skip "skipped" { assert false }
test "awaits" {
	await sleep(1)
	assert count == 0
}
type E = Errors { Bad }
function fail = (): Never throws E.Bad => { throw E.Bad }
test "catches" { assert (fail() catch _error => true) }
"#,
			),
		],
	);
	let (stdout, stderr, code) = fa(&["test", "--target=wasm"], &package, &[]);
	assert_eq!(code, 1, "{stdout}{stderr}");
	assert!(
		stdout.contains("4 passed, 1 failed, 1 skipped"),
		"{stdout}{stderr}"
	);
	assert!(
		stdout.contains("✗ fails") && stdout.contains("✓ catches"),
		"{stdout}{stderr}"
	);
}

#[test]
fn llvm_tests_time_out_and_continue_with_the_other_files() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	for target in ["native", "wasm"] {
		let package = scratch(
			&format!("{target}-timeout"),
			&[
				("package.fa", "export = { name = \"tests\" }\n"),
				(
					"library/slow.test.fa",
					"test \"waits\" { loop { await std.time.sleep(60000) } }\n",
				),
				(
					"library/quick.test.fa",
					"test \"continues\" { assert 1 == 1 }\n",
				),
			],
		);
		let (seconds, bound) = hang_limits();
		let (stdout, stderr, code) = fa_within(
			&["test", &format!("--target={target}")],
			&package,
			&[("FA_TEST_TIMEOUT", &seconds)],
			bound,
		);
		assert_eq!(code, 1, "{stdout}{stderr}");
		assert!(
			stdout.contains(&format!("its test didn't finish in {seconds} s"))
				&& stdout.contains("✓ continues"),
			"{stdout}{stderr}"
		);
		assert!(stdout.contains("1 passed, 1 failed"), "{stdout}{stderr}");
	}
}

/// A test file's own values are initialized once per test, as the other
/// modules' values, and only those the program reaches (as on Bun): a
/// value the tests don't read isn't initialized.
#[test]
fn a_test_files_values_are_initialized_once() {
	let package = scratch(
		"test-file-values",
		&[
			(
				"package.fa",
				"export = { name = \"values\", targets = [\"bun\", \"native\"] }\n",
			),
			(
				"library/next.fa",
				"export function = (value: Integer): Integer => value + 1\n",
			),
			(
				"library/next.test.fa",
				r#"function announce = (): Array<String> => {
	console.log("initialized")
	["a{next(1)}", "b"]
}
let plain = announce()
function shout = (): Integer => {
	console.log("unused initialized")
	1
}
let unused = shout()
test "first" {
	state inner = 0
	let direct = watch { console.log("direct", inner) }
	inner = next(inner)
	await Task.yield()
	assert plain.length == 2
}
test "second" { assert plain.length == 2 }
"#,
			),
		],
	);
	let expected =
		"initialized\ndirect 0\ndirect 1\n✓ first\ninitialized\n✓ second\n\n2 passed, 0 failed\n";
	if has_bun() {
		let (stdout, stderr, code) = fa(&["test"], &package, &[]);
		assert_eq!((stdout.as_str(), code), (expected, 0), "{stderr}");
	}
	if fa_codegen_llvm::llvm_available() {
		let (stdout, stderr, code) = fa(&["test", "--target=native"], &package, &[]);
		assert_eq!((stdout.as_str(), code), (expected, 0), "{stderr}");
	}
}
