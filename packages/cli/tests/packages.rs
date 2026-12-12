//! End-to-end tests of multi-file programs (advanced brief §15, §18): the
//! package fixtures of `tests/packages/` run through `fa run <package>` and
//! `fa test <package>`, `fa new package`, and the multi-file cases of the
//! analyzer (`-- file:` sections) that say what they print, written into a
//! folder and run through `fa run`, on Bun and natively (when the LLVM
//! backend is built; `-- skip-target: native` leaves a case out there).
//!
//! Bun is found on the `PATH` or in `~/.bun/bin`; without it, the tests
//! print a message and pass.

#[path = "../../analyzer/tests/support/fixture_notation.rs"]
mod fixture_notation;
#[path = "../../analyzer/tests/support/workers.rs"]
mod workers;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use fixture_notation::{after, file_sections};

/// Runs `fa` with arguments in a folder: `(stdout, stderr, exit code)`.
fn fa(arguments: &[&str], directory: &Path, cache: &Path) -> (String, String, i32) {
	fa_with(arguments, directory, cache, &[])
}

/// `fa` with environment variables.
fn fa_with(
	arguments: &[&str],
	directory: &Path,
	cache: &Path,
	variables: &[(&str, &str)],
) -> (String, String, i32) {
	let output = Command::new(env!("CARGO_BIN_EXE_fa"))
		.args(arguments)
		.envs(variables.iter().copied())
		.current_dir(directory)
		.env("XDG_CACHE_HOME", cache)
		.env_remove("CI")
		.output()
		.expect("`fa` runs");
	(
		String::from_utf8_lossy(&output.stdout).to_string(),
		String::from_utf8_lossy(&output.stderr).to_string(),
		output.status.code().unwrap_or(-1),
	)
}

/// Whether Bun is installed (the tests pass without it).
fn has_bun() -> bool {
	let found = fa_bun();
	if !found {
		eprintln!("Bun is not installed: the multi-file programs are not run");
	}
	found
}

fn fa_bun() -> bool {
	let name = if cfg!(windows) { "bun.exe" } else { "bun" };
	std::env::var_os("PATH").is_some_and(|path| {
		std::env::split_paths(&path).any(|directory| directory.join(name).is_file())
	}) || std::env::var_os("HOME")
		.is_some_and(|home| PathBuf::from(home).join(".bun/bin").join(name).is_file())
}

/// A scratch folder of this test binary.
fn scratch(name: &str) -> PathBuf {
	let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
	let _ = fs::remove_dir_all(&directory);
	fs::create_dir_all(&directory).unwrap();
	directory
}

fn fixtures() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/packages")
}

#[test]
fn a_package_runs_its_application() {
	if !has_bun() {
		return;
	}
	let cache = scratch("packages-run");
	let (stdout, stderr, code) = fa(&["run", "modules", "a", "b"], &fixtures(), &cache);
	assert_eq!(
		stdout, "1 2 3\nsibling x root y bar [a]\n2 11\n11\n0 [hello Ada]\n5 11 3 8\n2\n",
		"stderr: {stderr}"
	);
	assert_eq!(code, 3, "the entry function's exit code; stderr: {stderr}");
}

/// An async function of another module (design/async.md §4): awaited,
/// started and called blocking, on the streaming pipeline and on the
/// sequential one (an asynchronous mode given).
#[test]
fn a_package_awaits_the_functions_of_its_modules() {
	if !has_bun() {
		return;
	}
	let cache = scratch("packages-tasks");
	for arguments in [
		&["run", "tasks"][..],
		&["run", "--asynchronous=true", "tasks"],
	] {
		let (stdout, stderr, code) = fa(arguments, &fixtures(), &cache);
		assert_eq!(
			stdout, "hello awaited\nhello fast\nhello slow\nhello blocking\n",
			"{arguments:?}, stderr: {stderr}"
		);
		assert_eq!(code, 2, "{arguments:?}, stderr: {stderr}");
	}
}

/// Tests that await run as tasks (`faTestTask`): a started task runs while
/// the test waits; on the streaming pipeline and on the sequential one.
#[test]
fn a_package_runs_its_async_tests() {
	if !has_bun() {
		return;
	}
	let cache = scratch("packages-async-tests");
	for arguments in [
		&["test", "tasks"][..],
		&["test", "--asynchronous=true", "tasks"],
	] {
		let (stdout, stderr, code) = fa(arguments, &fixtures(), &cache);
		assert_eq!(
			stdout,
			"before\ntick\nafter\n✓ a started task runs while the test awaits\n✓ awaits a function of another module\n✓ a blocking test\n\n3 passed, 0 failed\n",
			"{arguments:?}, stderr: {stderr}"
		);
		assert_eq!(code, 0, "{arguments:?}, stderr: {stderr}");
	}
}

/// The same package compiled by the LLVM backend: natively, and to wasm
/// when Node or Bun runs it.
#[test]
fn a_package_runs_natively() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let cache = scratch("packages-native");
	for target in ["native", "wasm"] {
		if target == "wasm" && fa_codegen_llvm::javascript_runtime().is_err() {
			continue;
		}
		let option = format!("--target={target}");
		let (stdout, stderr, code) =
			fa(&["run", &option, "modules", "a", "b"], &fixtures(), &cache);
		assert_eq!(
			stdout, "1 2 3\nsibling x root y bar [a]\n2 11\n11\n0 [hello Ada]\n5 11 3 8\n2\n",
			"{target}, stderr: {stderr}"
		);
		assert_eq!(
			code, 3,
			"{target}: the entry function's exit code; stderr: {stderr}"
		);
	}
}

/// Maps whose layout depends on the whole program (dense entries, entries in
/// the probe array): every unit of a build per unit takes it from the facts
/// merged from all units (`fa-codegen-llvm`, `facts.rs`), so that a map made
/// in one unit and changed in another agrees with Bun.
#[test]
fn units_agree_on_the_layout_of_maps() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let cache = scratch("packages-maps");
	for target in ["native", "bun"] {
		if target == "bun" && !fa_bun() {
			continue;
		}
		let option = format!("--target={target}");
		let (stdout, stderr, code) = fa(&["run", &option, "maps"], &fixtures(), &cache);
		assert_eq!(
			stdout, "2 405 3 4 49 2442\n30 529\n9\n",
			"{target}, stderr: {stderr}"
		);
		assert_eq!(code, 0, "{target}, stderr: {stderr}");
	}
}

/// Relations across files (the module-level form of the relations page):
/// the collection of `people.fa`, the relation of `Person.fa`, written and
/// deleted by the other files, on Bun and natively (per unit, then as one
/// module).
#[test]
fn a_package_relates_the_types_of_its_files() {
	let expected = "2 1\n1 1\n{ name = \"Ana\" }\n{ name = \"Bao\" }\n{ name = \"Cleo\" }\nAna none 0\nBao none 0\nCleo none 0\nnone 0 0\n2 3\n";
	let cache = scratch("packages-relations");
	if fa_bun() {
		let (stdout, stderr, code) = fa(&["run", "relations"], &fixtures(), &cache);
		assert_eq!(stdout, expected, "bun, stderr: {stderr}");
		assert_eq!(code, 0, "bun, stderr: {stderr}");
	}
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	for split in ["1", "0"] {
		let (stdout, stderr, code) = fa_with(
			&["run", "--target=native", "relations"],
			&fixtures(),
			&cache,
			&[("FA_SPLIT", split)],
		);
		assert_eq!(stdout, expected, "native (split {split}), stderr: {stderr}");
		assert_eq!(code, 0, "native (split {split}), stderr: {stderr}");
	}
}

/// Reactivity across files: functions of the library, which declare no
/// reactivity, write relation sides and a `state` field of the
/// application's reactive town; only the `watch` blocks reading what changed
/// run again, on Bun and natively (per unit, then as one module).
#[test]
fn a_package_reacts_to_the_writes_of_its_library() {
	let expected = "Bao has 0\nCleo has 0\nAna is calm\nBao has 1\nAna is happy with Bao\nBao has 0\nCleo has 1\nAna is happy with Cleo\nCleo has 2\n";
	let cache = scratch("packages-reactive-relations");
	if fa_bun() {
		let (stdout, stderr, code) = fa(&["run", "reactiveRelations"], &fixtures(), &cache);
		assert_eq!(stdout, expected, "bun, stderr: {stderr}");
		assert_eq!(code, 0, "bun, stderr: {stderr}");
	}
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	for split in ["1", "0"] {
		let (stdout, stderr, code) = fa_with(
			&["run", "--target=native", "reactiveRelations"],
			&fixtures(),
			&cache,
			&[("FA_SPLIT", split)],
		);
		assert_eq!(stdout, expected, "native (split {split}), stderr: {stderr}");
		assert_eq!(code, 0, "native (split {split}), stderr: {stderr}");
	}
}

/// Never-negative fields in a build per unit (`fa-codegen-llvm`,
/// `proofs.rs`): a field counted up from zero in its own unit is proven, one
/// stored negative in another unit is not, and `get` counts it from the end.
#[test]
fn units_agree_on_never_negative_fields() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let cache = scratch("packages-cursors");
	for target in ["native", "bun"] {
		if target == "bun" && !fa_bun() {
			continue;
		}
		let option = format!("--target={target}");
		let (stdout, stderr, code) = fa(&["run", &option, "cursors"], &fixtures(), &cache);
		assert_eq!(stdout, "294 122\n", "{target}, stderr: {stderr}");
		assert_eq!(code, 0, "{target}, stderr: {stderr}");
	}
}

/// The files of a folder, recursively, by their path in it.
fn files_under(directory: &Path) -> Vec<(String, Vec<u8>)> {
	let mut files = Vec::new();
	let mut pending = vec![directory.to_path_buf()];
	while let Some(folder) = pending.pop() {
		for entry in fs::read_dir(&folder).unwrap() {
			let path = entry.unwrap().path();
			if path.is_dir() {
				pending.push(path);
			} else {
				let name = path.strip_prefix(directory).unwrap().display().to_string();
				files.push((name, fs::read(&path).unwrap()));
			}
		}
	}
	files.sort();
	files
}

/// A JavaScript package build generates the modules that depend on the
/// program's proofs once every unit is analyzed, from a re-analysis of
/// their unit (design/decisions.md, "JavaScript package builds use the
/// program's proofs like native per-unit builds"): generated that way
/// (`FA_DEFER_UNITS=1`: every unit), the modules are the same.
#[test]
fn a_re_analyzed_unit_generates_the_same_javascript() {
	let cache = scratch("packages-deferred");
	let mut outputs = Vec::new();
	for defer in ["0", "1"] {
		let output = cache.join(format!("out-{defer}"));
		let (_, stderr, code) = fa_with(
			&[
				"build",
				"--target=bun",
				"--minify=false",
				&format!("--output={}", output.display()),
				"modules",
			],
			&fixtures(),
			&cache,
			&[("FA_DEFER_UNITS", defer)],
		);
		assert_eq!(code, 0, "stderr: {stderr}");
		outputs.push(files_under(&output));
	}
	assert!(outputs[0].len() > 3, "{:?}", outputs[0]);
	for (first, second) in outputs[0].iter().zip(&outputs[1]) {
		assert_eq!(first.0, second.0);
		assert!(first.1 == second.1, "{} differs", first.0);
	}
	assert_eq!(outputs[0].len(), outputs[1].len());
}

/// A private array's index checks depend on stores in every unit. The
/// streaming builder must defer its module even when the first analysis
/// still has `INDEX_CHECK`, then use the merged claims during re-analysis.
#[test]
fn javascript_package_indices_use_every_units_field_stores() {
	let cache = scratch("packages-index-proofs-cache");
	let root = scratch("packages-index-proofs");
	fs::create_dir_all(root.join("library")).unwrap();
	fs::create_dir_all(root.join("application")).unwrap();
	fs::write(root.join("package.fa"), "export = { name = \"indices\" }\n").unwrap();
	fs::write(root.join("library/chain.fa"), "type Link = { next: UInt32 }\nmutable links: Array<Link> = [{ next = 0 }]\nfunction hop = (items: Array<Link>, from: UInt32): UInt32 throws IndexError => try items[try items[from].next].next\nexport function = (): UInt32 => hop(links, 0) catch error => 99\n").unwrap();
	fs::write(
		root.join("application/main.fa"),
		"export function = () => console.log(library.chain(), library.other())\n",
	)
	.unwrap();
	for (other, checked) in [
		("export function = (): UInt32 => 0\n", false),
		(
			"export function = (): UInt32 => {\n\tlet wide = { next = UInt32(1000000), extra = 1 }\n\twide.next\n}\n",
			true,
		),
	] {
		fs::write(root.join("library/other.fa"), other).unwrap();
		let output = root.join("out");
		let (_, stderr, code) = fa(
			&[
				"build",
				".",
				"--target=bun",
				"--minify=false",
				&format!("--output={}", output.display()),
			],
			&root,
			&cache,
		);
		assert_eq!(code, 0, "{stderr}");
		let code = fs::read_to_string(output.join("bun/library/chain.js")).unwrap();
		assert_eq!(code.contains("faIndex("), checked, "{code}");
	}
}

/// A package compiled per unit (design/parallel-pipeline.md §3.3): the
/// objects of its units (the cache of `fa run`) and its executable
/// (`fa build`, ThinLTO) are the same whatever the threads and the order
/// of the units.
#[test]
fn native_objects_are_the_same_whatever_the_threads() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let mut objects = Vec::new();
	let mut executables = Vec::new();
	for (threads, seed) in [("1", "0"), ("4", "7")] {
		let cache = scratch(&format!("packages-determinism-{threads}"));
		let variables = [("RAYON_NUM_THREADS", threads), ("FA_SCHEDULE_SEED", seed)];
		let (stdout, stderr, code) = fa_with(
			&["run", "--target=native", "modules", "a", "b"],
			&fixtures(),
			&cache,
			&variables,
		);
		assert_eq!(code, 3, "stdout: {stdout}, stderr: {stderr}");
		let directory = cache.join("fa/native/objects");
		let mut files: Vec<(String, Vec<u8>)> = fs::read_dir(&directory)
			.unwrap_or_else(|error| panic!("{}: {error}", directory.display()))
			.map(|entry| {
				let path = entry.unwrap().path();
				let name = path.file_name().unwrap().to_string_lossy().into_owned();
				(name, fs::read(&path).unwrap())
			})
			.collect();
		files.sort();
		assert!(!files.is_empty(), "no object in {}", directory.display());
		objects.push(files);
		let output = cache.join("out");
		let (_, stderr, code) = fa_with(
			&[
				"build",
				"--target=native",
				&format!("--output={}", output.display()),
				"modules",
			],
			&fixtures(),
			&cache,
			&variables,
		);
		assert_eq!(code, 0, "stderr: {stderr}");
		executables.push(fs::read(output.join("native/main")).unwrap());
	}
	assert!(objects[0] == objects[1], "the objects differ");
	assert!(executables[0] == executables[1], "the executables differ");
}

/// A release build of a package links with full LTO when its estimated
/// memory fits `FA_LLVM_MEMORY`, with ThinLTO above it; `--verbose` says
/// which (design/decisions.md, "Full LTO when it fits the memory budget").
#[test]
fn a_native_build_chooses_its_lto_by_the_memory_budget() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let cache = scratch("packages-lto");
	for (budget, expected) in [
		("512", "linked with full LTO"),
		("64", "linked with ThinLTO"),
	] {
		let output = cache.join(format!("out-{budget}"));
		let (stdout, stderr, code) = fa_with(
			&[
				"build",
				"--target=native",
				"--verbose",
				&format!("--output={}", output.display()),
				"modules",
			],
			&fixtures(),
			&cache,
			&[("FA_LLVM_MEMORY", budget)],
		);
		assert_eq!(code, 0, "stderr: {stderr}");
		assert!(stderr.contains(expected), "{budget} MB: {stderr}");
		let run = std::process::Command::new(output.join("native/main"))
			.args(["a", "b"])
			.output()
			.expect("the program runs");
		assert_eq!(
			String::from_utf8_lossy(&run.stdout),
			"1 2 3\nsibling x root y bar [a]\n2 11\n11\n0 [hello Ada]\n5 11 3 8\n2\n",
			"{budget} MB, stdout of the build: {stdout}"
		);
	}
}

/// `fa build --target=native` of a package writes into
/// `<package>/<build.output>/native/`, wherever it runs from.
#[test]
fn a_native_build_writes_into_the_output_of_the_package() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let cache = scratch("packages-native-output");
	let root = scratch("packages-native-output-package");
	let (_, stderr, code) = fa(&["new", "package", "farm"], &root, &cache);
	assert_eq!(code, 0, "{stderr}");
	let package = root.join("farm");
	fs::write(
		package.join("package.fa"),
		"export = {\n\tname = \"farm\"\n\tbuild = { output = \"out\" }\n}\n",
	)
	.unwrap();
	let (_, stderr, code) = fa(
		&["build", "--target=native"],
		&package.join("library"),
		&cache,
	);
	assert_eq!(code, 0, "{stderr}");
	assert!(package.join("out/native/main").is_file(), "{stderr}");
	assert!(!package.join("library/build").exists(), "{stderr}");
	let (_, stderr, code) = fa(&["build", "farm", "--target=native"], &root, &cache);
	assert_eq!(code, 0, "{stderr}");
	assert!(!root.join("build").exists(), "{stderr}");
}

/// `fa build` of a package without `--target` builds every target of its
/// configuration, and reports each one.
#[test]
fn a_package_builds_for_each_of_its_targets() {
	let cache = scratch("packages-targets");
	let root = scratch("packages-targets-package");
	let (_, stderr, code) = fa(&["new", "package", "farm"], &root, &cache);
	assert_eq!(code, 0, "{stderr}");
	let package = root.join("farm");
	fs::write(
		package.join("package.fa"),
		"export = {\n\tname = \"farm\"\n\ttargets = [\"web\", \"node\"]\n}\n",
	)
	.unwrap();
	let output = scratch("packages-targets-output");
	let option = format!("--output={}", output.display());
	let (_, stderr, code) = fa(&["build", &option, "--minify=false"], &package, &cache);
	assert_eq!(code, 0, "{stderr}");
	assert!(output.join("web/main.js").is_file(), "{stderr}");
	assert!(output.join("node/main.js").is_file(), "{stderr}");
	assert!(!output.join("bun").exists(), "{stderr}");
	assert!(
		stderr.contains("fa build: `web` built, `node` built"),
		"{stderr}"
	);
	// without `--output`: `<package>/build/<target>/`
	let (_, stderr, code) = fa(&["build", "--minify=false"], &package, &cache);
	assert_eq!(code, 0, "{stderr}");
	assert!(package.join("build/web/main.js").is_file(), "{stderr}");
	assert!(package.join("build/node/main.js").is_file(), "{stderr}");
}

/// `fa build` of a standalone file without `--target` builds the default
/// targets, like a package without `targets`.
#[test]
fn a_standalone_file_builds_for_the_default_targets() {
	let cache = scratch("packages-standalone-targets");
	let root = scratch("packages-standalone-targets-root");
	fs::write(root.join("main.fa"), "console.log(\"hi\")\n").unwrap();
	let (_, stderr, _) = fa(&["build", "main.fa", "--minify=false"], &root, &cache);
	assert!(stderr.contains("fa build: target `web`"), "{stderr}");
	assert!(stderr.contains("fa build: target `native`"), "{stderr}");
	assert!(root.join("build/web/main.js").is_file(), "{stderr}");
	assert!(root.join("build/bun/main.js").is_file(), "{stderr}");
	if fa_codegen_llvm::llvm_available() {
		assert!(
			stderr.contains("fa build: `web` built, `bun` built, `native` built"),
			"{stderr}"
		);
		assert!(root.join("build/native/main").is_file(), "{stderr}");
	} else {
		assert!(stderr.contains("`native` failed"), "{stderr}");
	}
}

/// A script of a package built without `--target` builds its package's
/// `targets`.
#[test]
fn a_script_builds_for_the_targets_of_its_package() {
	let cache = scratch("packages-script-targets");
	let root = scratch("packages-script-targets-root");
	let (_, stderr, code) = fa(&["new", "package", "farm"], &root, &cache);
	assert_eq!(code, 0, "{stderr}");
	let package = root.join("farm");
	fs::write(
		package.join("package.fa"),
		"export = {\n\tname = \"farm\"\n\ttargets = [\"web\", \"node\"]\n}\n",
	)
	.unwrap();
	fs::create_dir_all(package.join("scripts")).unwrap();
	fs::write(package.join("scripts/seed.fa"), "console.log(\"seed\")\n").unwrap();
	let output = scratch("packages-script-targets-output");
	let option = format!("--output={}", output.display());
	let arguments = ["build", "scripts/seed.fa", &option, "--minify=false"];
	let (_, stderr, code) = fa(&arguments, &package, &cache);
	assert_eq!(code, 0, "{stderr}");
	assert!(
		stderr.contains("fa build: `web` built, `node` built"),
		"{stderr}"
	);
	assert!(output.join("web/main.js").is_file(), "{stderr}");
	assert!(output.join("node/main.js").is_file(), "{stderr}");
	assert!(!output.join("bun").exists(), "{stderr}");
}

/// A standalone program using a foreign file is built by default for the
/// targets that can call C only.
#[test]
fn a_standalone_program_calling_c_leaves_out_the_web() {
	let cache = scratch("packages-standalone-foreign");
	let root = scratch("packages-standalone-foreign-root");
	fs::write(
		root.join("clib.foreign.fa"),
		"function absolute: (value: Int32) => Int32 = @extern(\"abs\")\n\nexport function = (value: Int32): Int32 => absolute(value)\n",
	)
	.unwrap();
	fs::write(root.join("main.fa"), "console.log(clib(-3))\n").unwrap();
	let (_, stderr, _) = fa(&["build", "main.fa", "--minify=false"], &root, &cache);
	assert!(stderr.contains("fa build: target `bun`"), "{stderr}");
	assert!(stderr.contains("fa build: target `native`"), "{stderr}");
	assert!(!stderr.contains("target `web`"), "{stderr}");
	assert!(!root.join("build/web").exists(), "{stderr}");
}

/// `fa new package` refuses a name that isn't an identifier (it would
/// break `package.fa`).
#[test]
fn a_new_package_needs_an_identifier() {
	let cache = scratch("packages-new-name");
	let root = scratch("packages-new-name-root");
	for name in ["my\"farm", "farm{x}", "2farm", "my-farm"] {
		let (_, stderr, code) = fa(&["new", "package", name], &root, &cache);
		assert_eq!(code, 1, "{name}: {stderr}");
		assert!(stderr.contains("error[CLI008]"), "{name}: {stderr}");
		assert!(!root.join(name).exists(), "{name}");
	}
	let (_, stderr, code) = fa(&["new", "package", "nested/my_farm"], &root, &cache);
	assert_eq!(code, 0, "{stderr}");
	assert!(root.join("nested/my_farm/package.fa").is_file());
}

/// `fa format` without a path formats the closest package, else the
/// workspace.
#[test]
fn format_without_a_path_formats_the_closest_package() {
	let cache = scratch("packages-format");
	let root = scratch("packages-format-workspace");
	for (path, text) in [
		("workspace.fa", "export = { name = \"w\" }\n"),
		("packages/a/package.fa", "export = { name = \"a\" }\n"),
		("packages/a/library/x.fa", "export = 1+2\n"),
		("packages/b/package.fa", "export = { name = \"b\" }\n"),
		("packages/b/library/y.fa", "export = 1+2\n"),
	] {
		let path = root.join(path);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, text).unwrap();
	}
	let (stdout, stderr, code) = fa(
		&["format", "--check"],
		&root.join("packages/a/library"),
		&cache,
	);
	assert_eq!(code, 1, "{stderr}");
	assert!(stdout.contains("x.fa"), "{stdout}");
	assert!(
		!stdout.contains("y.fa"),
		"only the closest package: {stdout}"
	);
	let (stdout, _, code) = fa(&["format", "--check"], &root.join("packages"), &cache);
	assert_eq!(code, 1);
	assert!(
		stdout.contains("x.fa") && stdout.contains("y.fa"),
		"the workspace: {stdout}"
	);
}

/// `fa check --format=json`: one JSON object per diagnostic on stdout.
#[test]
fn check_prints_json_diagnostics() {
	let cache = scratch("packages-json");
	let root = scratch("packages-json-root");
	fs::write(root.join("main.fa"), "let a = 1\nlet b: Int8 = 300\n").unwrap();
	let (stdout, stderr, code) = fa(&["check", "main.fa", "--format=json"], &root, &cache);
	assert_eq!(code, 1, "{stderr}");
	assert_eq!(stderr, "");
	let lines: Vec<&str> = stdout.lines().collect();
	assert_eq!(lines.len(), 1, "{stdout}");
	assert!(
		lines[0].starts_with(
			"{\"file\":\"main.fa\",\"range\":{\"start\":{\"line\":2,\"column\":15},\"end\":{\"line\":2,\"column\":18}},\"severity\":\"error\",\"code\":\"E-NUM-6\",\"message\":\""
		),
		"{stdout}"
	);
	let (_, stderr, code) = fa(&["check", "main.fa", "--format=xml"], &root, &cache);
	assert_eq!(code, 1);
	assert!(stderr.contains("--format=json"), "{stderr}");
}

/// A function that may fail, awaited by the fixtures of `fa check --fix`.
const ASYNC_ONE: &str =
	"async function one = (): Integer throws ParseError => try Integer.parse(\"1\")\n";

/// `fa check --fix` on a file: two fixes on one line (`E-ERR-8`, `await try`
/// written for `try await`), applied and checked again; a second run
/// changes nothing; the fixed program runs.
#[test]
fn check_fix_rewrites_a_file_and_a_second_run_changes_nothing() {
	let cache = scratch("fix-file");
	let root = scratch("fix-file-root");
	let source = format!(
		"{ASYNC_ONE}function add = (a: Integer, b: Integer) => a + b\n\
		async function total = (): Integer throws ParseError => add(await try one(), await (try one()))\n\
		console.log(try await total())\n"
	);
	fs::write(root.join("main.fa"), &source).unwrap();
	let (_, stderr, code) = fa(&["check", "main.fa", "--fix"], &root, &cache);
	assert_eq!(stderr, "main.fa: 2 fixes applied\n");
	assert_eq!(code, 0);
	let fixed = fs::read_to_string(root.join("main.fa")).unwrap();
	assert_eq!(
		fixed,
		source.replace(
			"add(await try one(), await (try one()))",
			"add(try await one(), try await (one()))"
		)
	);
	let (_, stderr, code) = fa(&["check", "main.fa", "--fix"], &root, &cache);
	assert_eq!((stderr.as_str(), code), ("", 0));
	assert_eq!(fs::read_to_string(root.join("main.fa")).unwrap(), fixed);
	if has_bun() {
		let (stdout, stderr, code) = fa(&["run", "main.fa"], &root, &cache);
		assert_eq!((stdout.as_str(), code), ("2\n", 0), "{stderr}");
	}
}

/// `fa check --fix` applies the fixable diagnostic next to an error without
/// a fix, which stays (exit code 1); with `--format=json` it prints the
/// diagnostics that remain, and a fix has its edits.
#[test]
fn check_fix_keeps_the_errors_without_a_fix() {
	let cache = scratch("fix-unfixable");
	let root = scratch("fix-unfixable-root");
	let source = format!(
		"{ASYNC_ONE}async function total = (): Integer throws ParseError => await try one()\n\
		let small: Int8 = 300\n"
	);
	fs::write(root.join("main.fa"), &source).unwrap();
	let (stdout, _, code) = fa(&["check", "main.fa", "--format=json"], &root, &cache);
	assert_eq!(code, 1);
	assert_eq!(stdout.lines().count(), 2, "{stdout}");
	assert!(
		stdout.contains(
			"\"code\":\"E-ERR-8\",\"message\":\"`try` is written before `await`: write `try await one()`\",\"fixes\":[{\"title\":\"Write `try` before `await`\",\"edits\":[{\"file\":\"main.fa\",\"span\":{\"start\":133,\"end\":133},\"range\":{\"start\":{\"line\":2,\"column\":57},\"end\":{\"line\":2,\"column\":57}},\"replacement\":\"try \"},{\"file\":\"main.fa\",\"span\":{\"start\":139,\"end\":143}"
		),
		"{stdout}"
	);
	let (stdout, stderr, code) = fa(
		&["check", "main.fa", "--fix", "--format=json"],
		&root,
		&cache,
	);
	assert_eq!(code, 1);
	assert_eq!(stderr, "main.fa: 1 fix applied\n");
	assert_eq!(stdout.lines().count(), 1, "{stdout}");
	assert!(stdout.contains("\"code\":\"E-NUM-6\""), "{stdout}");
	assert!(
		fs::read_to_string(root.join("main.fa"))
			.unwrap()
			.contains("=> try await one()\n")
	);
}

/// `fa check --fix` on a package rewrites each file with a fix, and on a
/// workspace every package.
#[test]
fn check_fix_rewrites_the_files_of_a_package_and_of_a_workspace() {
	let cache = scratch("fix-workspace");
	let root = scratch("fix-workspace-root");
	let one = format!("export {}", ASYNC_ONE.replace(" one", ""));
	let awaiting = "export async function = (): Integer throws ParseError => await try one()\n";
	for (path, text) in [
		("workspace.fa", "export = { name = \"w\" }\n".to_string()),
		(
			"packages/a/package.fa",
			"export = { name = \"a\" }\n".to_string(),
		),
		("packages/a/library/one.fa", one.clone()),
		("packages/a/library/x.fa", awaiting.to_string()),
		("packages/a/library/y.fa", awaiting.to_string()),
		(
			"packages/b/package.fa",
			"export = { name = \"b\" }\n".to_string(),
		),
		("packages/b/library/one.fa", one),
		("packages/b/library/z.fa", awaiting.to_string()),
	] {
		let path = root.join(path);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, text).unwrap();
	}
	let (_, stderr, code) = fa(&["check", "--fix"], &root.join("packages/a"), &cache);
	assert_eq!(code, 0, "{stderr}");
	assert_eq!(
		stderr,
		"library/x.fa: 1 fix applied\nlibrary/y.fa: 1 fix applied\n"
	);
	let (_, stderr, code) = fa(&["check", "--fix"], &root, &cache);
	assert_eq!(code, 0, "{stderr}");
	assert!(stderr.contains("z.fa: 1 fix applied\n"), "{stderr}");
	assert!(!stderr.contains("x.fa"), "{stderr}");
	for path in [
		"packages/a/library/x.fa",
		"packages/a/library/y.fa",
		"packages/b/library/z.fa",
	] {
		let text = fs::read_to_string(root.join(path)).unwrap();
		assert!(text.ends_with("=> try await one()\n"), "{path}: {text}");
	}
}

/// A package of `files` (path, text) in a scratch folder.
fn scratch_package(name: &str, configuration: &str, files: &[(&str, &str)]) -> PathBuf {
	let root = scratch(name);
	fs::write(root.join("package.fa"), configuration).unwrap();
	let one = format!("export {}", ASYNC_ONE.replace(" one", ""));
	for (path, text) in [("library/one.fa", one.as_str())].iter().chain(files) {
		let path = root.join(path);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, text).unwrap();
	}
	root
}

/// A diagnostic that only the analysis for another target reports is fixed
/// too, on both analysis paths.
#[test]
fn check_fix_applies_a_fix_found_for_another_target() {
	let cache = scratch("fix-target-cache");
	let text = "export async function = (): Integer throws ParseError => {\n\
		\t@if std.build.target is \"web\" {\n\t\treturn await try one()\n\t} @else {\n\t\treturn try await one()\n\t}\n}\n";
	for pipeline in ["1", "0"] {
		let root = scratch_package(
			&format!("fix-target-{pipeline}"),
			"export = { name = \"t\", targets = [\"bun\", \"web\"] }\n",
			&[("library/x.fa", text)],
		);
		let arguments = ["check", "--fix", "--format=json"];
		let (stdout, stderr, code) =
			fa_with(&arguments, &root, &cache, &[("FA_PIPELINE", pipeline)]);
		assert_eq!(
			(stdout.as_str(), stderr.as_str(), code),
			("", "library/x.fa: 1 fix applied\n", 0)
		);
		let fixed = fs::read_to_string(root.join("library/x.fa")).unwrap();
		assert_eq!(fixed, text.replace("await try one", "try await one"));
	}
}

/// A file that can't be written doesn't hide the files changed: they are
/// reported, the package is checked again, and the exit code is 1.
#[test]
fn check_fix_reports_the_files_changed_when_one_fails() {
	use std::os::unix::fs::PermissionsExt;
	let cache = scratch("fix-mixed-cache");
	let awaiting = "export async function = (): Integer throws ParseError => await try one()\n";
	let root = scratch_package(
		"fix-mixed",
		"export = { name = \"m\" }\n",
		&[("library/x.fa", awaiting), ("library/y.fa", awaiting)],
	);
	let read_only = root.join("library/y.fa");
	fs::set_permissions(&read_only, fs::Permissions::from_mode(0o444)).unwrap();
	let (stdout, stderr, code) = fa(&["check", "--fix", "--format=json"], &root, &cache);
	assert_eq!(code, 1);
	assert!(
		stderr.starts_with("library/x.fa: 1 fix applied\n"),
		"{stderr}"
	);
	assert!(
		stderr.contains("y.fa: can't be opened for writing"),
		"{stderr}"
	);
	assert_eq!(stdout.lines().count(), 1, "{stdout}");
	assert!(stdout.contains("\"file\":\"library/y.fa\""), "{stdout}");
	assert_eq!(fs::read_to_string(&read_only).unwrap(), awaiting);
}

/// In a workspace, every package is fixed before any is checked: a fix in a
/// dependency doesn't leave its old error in the package that uses it.
#[test]
fn check_fix_checks_the_workspace_after_fixing_every_package() {
	let cache = scratch("fix-order-cache");
	let root = scratch("fix-order");
	fs::write(root.join("workspace.fa"), "export = { name = \"order\" }\n").unwrap();
	let awaiting = "export async function = (): Integer throws ParseError => await try one()\n";
	for (name, files) in [
		(
			"a",
			vec![
				("dependencies.fa", "export = { dependency = \"../b\" }\n"),
				(
					"library/uses.fa",
					"export async function = (): Integer throws ParseError => try await dependency.x()\n",
				),
			],
		),
		("b", vec![("library/x.fa", awaiting)]),
	] {
		let package = scratch_package(
			&format!("fix-order-{name}"),
			&format!("export = {{ name = \"{name}\" }}\n"),
			&files,
		);
		fs::create_dir_all(root.join("packages")).unwrap();
		fs::rename(&package, root.join("packages").join(name)).unwrap();
	}
	let (stdout, stderr, code) = fa(&["check", "--fix", "--format=json"], &root, &cache);
	assert_eq!((stdout.as_str(), code), ("", 0), "{stderr}");
	assert!(stderr.contains("library/x.fa: 1 fix applied"), "{stderr}");
	// each package is named once, an unknown one is reported once
	assert_eq!(stderr.matches("package `a`").count(), 1, "{stderr}");
	let (_, stderr, code) = fa(&["check", "--fix", "missing"], &root, &cache);
	assert_eq!(code, 1);
	assert_eq!(stderr.matches("CLI004").count(), 1, "{stderr}");
}

/// `fa check --fix` never edits a file through a symbolic link, the file
/// itself or a folder of its path.
#[test]
fn check_fix_refuses_a_path_through_a_link() {
	let cache = scratch("fix-link-cache");
	let root = scratch("fix-link");
	let outside = root.join("outside");
	fs::create_dir_all(&outside).unwrap();
	let source = format!(
		"{ASYNC_ONE}async function total = (): Integer throws ParseError => await try one()\n"
	);
	fs::write(outside.join("main.fa"), &source).unwrap();
	std::os::unix::fs::symlink(&outside, root.join("alias")).unwrap();
	std::os::unix::fs::symlink(outside.join("main.fa"), root.join("main.fa")).unwrap();
	for path in ["alias/main.fa", "main.fa"] {
		let (_, stderr, code) = fa(&["check", path, "--fix"], &root, &cache);
		assert_eq!(code, 1, "{stderr}");
		assert!(stderr.contains("is a symbolic link"), "{stderr}");
	}
	assert_eq!(fs::read_to_string(outside.join("main.fa")).unwrap(), source);
}

/// A computed `package.fa`, `static` values read from a file and from a
/// library function, `std.package` and `std.build` (advanced brief §12, §16.3).
#[test]
fn a_package_computes_its_configuration_and_compile_time_values() {
	let cache = scratch("packages-comptime");
	let (_, stderr, code) = fa(&["check", "comptime"], &fixtures(), &cache);
	assert_eq!(code, 0, "{stderr}");
	if !has_bun() {
		return;
	}
	let (stdout, stderr, code) = fa(&["run", "comptime"], &fixtures(), &cache);
	assert_eq!(
		stdout, "Hello\n[0, 1, 4, 9, 16]\nreadable\n1.2.0\nbun\n",
		"stderr: {stderr}"
	);
	assert_eq!(code, 0, "stderr: {stderr}");
}

#[test]
fn a_package_checks_and_builds() {
	let cache = scratch("packages-check");
	let (_, stderr, code) = fa(&["check", "modules"], &fixtures(), &cache);
	assert_eq!(code, 0, "{stderr}");
	let output = scratch("packages-build");
	let target = format!("--output={}", output.display());
	let arguments = ["build", "modules", &target, "--target=bun"];
	let (_, stderr, code) = fa(&arguments, &fixtures(), &cache);
	assert_eq!(code, 0, "{stderr}");
	// `--output=<directory>` writes into `<directory>/<target>/`
	let output = output.join("bun");
	for module in [
		"main.js",
		"$runtime.js",
		"application/main.js",
		"library/counter.js",
		"library/(utils)/bracket.js",
	] {
		assert!(output.join(module).is_file(), "{module} is written");
	}
	assert!(
		!output.join("library/counter.test.js").exists(),
		"tests aren't built"
	);
}

/// `--declarations` on a package: a `.d.ts` next to each module (even
/// minified, the declarations stay readable), and `main.d.ts`.
#[test]
fn a_package_declares_the_types_of_its_modules() {
	let cache = scratch("packages-declarations");
	let output = scratch("packages-declarations-output");
	let target = format!("--output={}", output.display());
	let arguments = [
		"build",
		"modules",
		&target,
		"--target=bun",
		"--declarations",
	];
	let (_, stderr, code) = fa(&arguments, &fixtures(), &cache);
	assert_eq!(code, 0, "{stderr}");
	let output = output.join("bun");
	for module in [
		"main.d.ts",
		"application/main.d.ts",
		"library/counter.d.ts",
		"library/(utils)/bracket.d.ts",
	] {
		let text = fs::read_to_string(output.join(module))
			.unwrap_or_else(|error| panic!("{module}: {error}"));
		assert!(text.starts_with("// Generated by fa"), "{module}: {text}");
	}
	let counter = fs::read_to_string(output.join("library/counter.d.ts")).unwrap();
	assert!(counter.contains("export declare "), "{counter}");
	assert!(
		!output.join("library/counter.test.d.ts").exists(),
		"tests aren't built"
	);
}

#[test]
fn timings_report_the_phases_and_sizes() {
	let cache = scratch("packages-timings");
	let (_, stderr, code) = fa(&["check", "modules", "--timings"], &fixtures(), &cache);
	assert_eq!(code, 0, "{stderr}");
	for line in [
		"timings: fa check",
		"phase parse",
		"phase analysis",
		"phase total",
		"units ",
		"types ",
		"trees ",
	] {
		assert!(stderr.contains(line), "`{line}` in:\n{stderr}");
	}
	let output = scratch("packages-timings-build");
	let target = format!("--output={}", output.display());
	let arguments = [
		"build",
		"modules",
		&target,
		"--target=bun",
		"--minify=false",
		"--timings",
	];
	let (_, stderr, code) = fa(&arguments, &fixtures(), &cache);
	assert_eq!(code, 0, "{stderr}");
	for line in ["timings: fa build", "phase generation", "phase write"] {
		assert!(stderr.contains(line), "`{line}` in:\n{stderr}");
	}
	let (_, stderr, _) = fa(&["check", "modules"], &fixtures(), &cache);
	assert!(!stderr.contains("timings:"), "{stderr}");
}

#[test]
fn a_package_runs_its_tests() {
	if !has_bun() {
		return;
	}
	let cache = scratch("packages-test");
	let (stdout, stderr, code) = fa(&["test", "modules"], &fixtures(), &cache);
	assert_eq!(
		stdout,
		concat!(
			"✓ increments\n",
			"✓ starts again from zero\n",
			"✓ runs the watch blocks when the test waits\n",
			"✓ counts a visit\n",
			"✓ fresh values\n",
			"✗ fails (library/visits.test.fa:9)\n",
			"  assert visits == 2\n",
			"         ↳ left: 0, right: 2\n",
			"\n",
			"5 passed, 1 failed, 1 skipped\n",
		),
		"stderr: {stderr}"
	);
	assert_eq!(code, 1);
	// the tests of a package run on the parallel pipeline: the sequential
	// analysis gives the same
	let sequential = fa_with(
		&["test", "modules"],
		&fixtures(),
		&cache,
		&[("FA_PIPELINE", "0")],
	);
	assert_eq!(sequential, (stdout.clone(), stderr.clone(), code));
	// each test file runs in a process of its own: one at a time, or many
	// at once, the report is the same, in the order of the files
	for workers in ["1", "3"] {
		let again = fa_with(
			&["test", "modules"],
			&fixtures(),
			&cache,
			&[("FA_TEST_WORKERS", workers)],
		);
		assert_eq!(again, (stdout.clone(), stderr.clone(), code), "{workers}");
	}
}

/// `fa test --target=native`: the same tests compiled by the LLVM backend,
/// one run per test, reported as on Bun; tests that await run as tasks.
#[test]
fn a_package_runs_its_tests_natively() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	let cache = scratch("packages-test-native");
	let (stdout, stderr, code) = fa(&["test", "--target=native", "modules"], &fixtures(), &cache);
	assert_eq!(
		stdout,
		concat!(
			"✓ increments\n",
			"✓ starts again from zero\n",
			"✓ runs the watch blocks when the test waits\n",
			"✓ counts a visit\n",
			"✓ fresh values\n",
			"✗ fails (library/visits.test.fa:9)\n",
			"  assert visits == 2\n",
			"         ↳ left: 0, right: 2\n",
			"\n",
			"5 passed, 1 failed, 1 skipped\n",
		),
		"stderr: {stderr}"
	);
	assert_eq!(code, 1);
	let (stdout, stderr, code) = fa(&["test", "--target=native", "tasks"], &fixtures(), &cache);
	assert_eq!(
		stdout,
		"before\ntick\nafter\n✓ a started task runs while the test awaits\n✓ awaits a function of another module\n✓ a blocking test\n\n3 passed, 0 failed\n",
		"stderr: {stderr}"
	);
	assert_eq!(code, 0, "stderr: {stderr}");
}

#[test]
fn errors_name_their_files() {
	let directory = scratch("packages-errors");
	for (path, text) in [
		(
			"package.fa",
			"export = { name = \"broken\", target = [\"web\"] }\n",
		),
		("library/a.fa", "export = b + 1\n"),
		("library/b.fa", "export = a + 1\n"),
		("library/my-file.fa", "export = 1\n"),
		(
			"application/main.fa",
			"export function = (count: Integer) => {}\n",
		),
	] {
		let path = directory.join(path);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, text).unwrap();
	}
	let (_, stderr, code) = fa(&["check"], &directory, &directory.join("cache"));
	assert_eq!(code, 1);
	for expected in [
		"package.fa:1:29: error[E-OBJ-1]: `target` is not a field of `PackageConfiguration`: did you mean `targets`?",
		"library/a.fa:1:1: error[MOD007]",
		"library/b.fa:1:1: error[MOD007]",
		"library/my-file.fa:1:1: error[MOD001]",
		"application/main.fa:1:1: error[MOD015]",
	] {
		assert!(stderr.contains(expected), "`{expected}` in:\n{stderr}");
	}
	let (_, stderr, code) = fa(
		&["check"],
		&scratch("packages-none"),
		&directory.join("cache"),
	);
	assert_eq!(code, 1);
	assert!(stderr.contains("CLI001"), "{stderr}");
}

#[test]
fn new_package_scaffolds_a_tested_package() {
	let directory = scratch("packages-new");
	let cache = directory.join("cache");
	let (_, stderr, code) = fa(&["new", "package", "hello"], &directory, &cache);
	assert_eq!(code, 0, "{stderr}");
	let (_, stderr, code) = fa(&["new", "package", "hello"], &directory, &cache);
	assert_eq!(code, 1);
	assert!(stderr.contains("CLI007"), "{stderr}");
	let package = directory.join("hello");
	let (_, stderr, code) = fa(&["check"], &package, &cache);
	assert_eq!(code, 0, "{stderr}");
	if !has_bun() {
		return;
	}
	let (stdout, stderr, code) = fa(&["run", ".", "Ada"], &package, &cache);
	assert_eq!((stdout.as_str(), code), ("Hello, Ada!\n", 0), "{stderr}");
	let (stdout, stderr, code) = fa(&["test"], &package, &cache);
	assert_eq!(code, 0, "{stdout}{stderr}");
	assert!(stdout.contains("1 passed, 0 failed"), "{stdout}");
}

/// A multi-file case of the analyzer: its files, what it prints, its exit
/// code, its arguments.
struct Case {
	files: Vec<(String, String)>,
	stdout: Vec<String>,
	exit: i32,
	pending: bool,
	/// `-- skip-target: …`: the targets it doesn't run on.
	skip_targets: Vec<String>,
}

/// Reads the `-- file:` sections and the `prints:` / `exit:` annotations.
fn parse_case(text: &str) -> Option<Case> {
	let mut case = Case {
		files: file_sections(text),
		stdout: Vec::new(),
		exit: 0,
		pending: false,
		skip_targets: Vec::new(),
	};
	for line in text.lines() {
		if let Some(targets) = after(line, "-- skip-target:") {
			case.skip_targets
				.extend(targets.split_whitespace().map(str::to_string));
		}
		let trimmed = line.trim_start();
		if trimmed.starts_with("-- file:") {
			continue;
		}
		if trimmed.starts_with("-- pending") || trimmed.starts_with("-- error") {
			case.pending = true;
		}
		// the printed text as written: no `"text"` nor `×3` notation here
		if let Some(printed) = after(line, "-- prints:") {
			case.stdout.push(printed.trim().to_string());
		}
		if let Some(code) = after(line, "-- exit:") {
			case.exit = code.trim().parse().ok()?;
		}
		if line.contains("-- error") || line.contains("-- warning") {
			case.pending = true;
		}
	}
	(case.files.len() > 1 && !case.stdout.is_empty()).then_some(case)
}

#[test]
fn multi_file_cases_print_what_they_say() {
	if !has_bun() {
		return;
	}
	multi_file_cases("bun");
}

#[test]
fn resources_of_an_imported_foreign_namespace_are_destroyed_on_bun() {
	if !has_bun() {
		return;
	}
	let case = parse_case(include_str!(
		"../../analyzer/tests/cases/modules/foreign-namespace-destroy.fa"
	))
	.unwrap();
	let directory = scratch("foreign-namespace-resources");
	for (file, text) in &case.files {
		fs::write(directory.join(file), text).unwrap();
	}
	let (stdout, stderr, code) = fa(
		&["run", "--target=bun", "main.fa"],
		&directory,
		&directory.join("cache"),
	);
	assert_eq!(code, case.exit, "{stdout}{stderr}");
	assert_eq!(stdout.lines().collect::<Vec<_>>(), case.stdout, "{stderr}");
}

/// The same cases compiled by the LLVM backend (per unit, as `fa run`
/// compiles a package).
#[test]
fn multi_file_cases_print_what_they_say_natively() {
	if !fa_codegen_llvm::llvm_available() {
		eprintln!("{}", fa_codegen_llvm::LLVM_MISSING);
		return;
	}
	multi_file_cases("native");
}

/// Runs the multi-file cases that print on a target.
fn multi_file_cases(target: &str) {
	let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../analyzer/tests/cases");
	let mut paths = Vec::new();
	let mut pending = vec![cases.clone()];
	while let Some(directory) = pending.pop() {
		for entry in fs::read_dir(&directory).unwrap() {
			let path = entry.unwrap().path();
			if path.is_dir() {
				pending.push(path);
			} else if path.extension().is_some_and(|extension| extension == "fa") {
				paths.push(path);
			}
		}
	}
	paths.sort();
	let selected: Vec<_> = paths
		.iter()
		.enumerate()
		.filter_map(|(index, path)| {
			let case = parse_case(&fs::read_to_string(path).unwrap())?;
			let skipped = case.skip_targets.iter().any(|skipped| skipped == target);
			(!case.pending && !skipped).then_some((index, path, case))
		})
		.collect();
	// a few cases at once (`FA_LLVM_TEST_COMPILATIONS`, 4 by default)
	let failures = workers::run_cases(&selected, |(index, path, case)| {
		let directory = scratch(&format!("packages-case-{target}-{index}"));
		let is_package = case
			.files
			.iter()
			.any(|(path, _)| path.starts_with("library/") || path.starts_with("application/"));
		if is_package {
			fs::write(
				directory.join("package.fa"),
				"export = { name = \"case\" }\n",
			)
			.unwrap();
		}
		for (file, text) in &case.files {
			let file = directory.join(file);
			fs::create_dir_all(file.parent().unwrap()).unwrap();
			fs::write(file, text).unwrap();
		}
		let program = if is_package {
			".".to_string()
		} else {
			case.files[0].0.clone()
		};
		let option = format!("--target={target}");
		let (stdout, stderr, code) = fa(
			&["run", &option, &program],
			&directory,
			&directory.join("cache"),
		);
		let printed: Vec<String> = stdout.lines().map(str::to_string).collect();
		if printed != case.stdout || code != case.exit {
			return Err(format!(
				"{}: printed {printed:?} (exit {code}), expected {:?} (exit {})\n{stderr}",
				path.strip_prefix(&cases).unwrap_or(path).display(),
				case.stdout,
				case.exit
			));
		}
		Ok(())
	});
	eprintln!("{} multi-file cases ran on {target}", selected.len());
	assert!(failures.is_empty(), "{}", failures.join("\n"));
}
