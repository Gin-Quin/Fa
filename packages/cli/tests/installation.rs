//! Exercise tool selection from the real executable, with no inherited tools.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

fn llvm_tool(name: &str) -> PathBuf {
	option_env!("LLVM_SYS_181_PREFIX")
		.map(|prefix| Path::new(prefix).join("bin").join(name))
		.expect("a build with LLVM has an LLVM prefix")
}

fn tool(path: &Path, message: &str) {
	fs::write(path, format!("#!/bin/sh\necho '{message}'\n")).unwrap();
	fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn run(command: &mut Command, arguments: &[&str], code: i32, expected: &str) -> String {
	let output = command.args(arguments).output().unwrap();
	let text = format!(
		"{}{}",
		String::from_utf8_lossy(&output.stdout),
		String::from_utf8_lossy(&output.stderr)
	);
	assert_eq!(output.status.code(), Some(code), "{arguments:?}: {text}");
	assert!(text.contains(expected), "{arguments:?}: {text}");
	text
}

#[test]
fn moved_installation_uses_its_private_tools_through_a_symlink() {
	let temporary = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
	let project = temporary.path();
	let original = project.join("original");
	let moved = project.join("new location");
	fs::create_dir_all(original.join("bin")).unwrap();
	fs::hard_link(env!("CARGO_BIN_EXE_fa"), original.join("bin/fa")).unwrap();
	fs::create_dir(original.join("libexec")).unwrap();
	fs::rename(original, &moved).unwrap();
	symlink(moved.join("bin/fa"), project.join("fa")).unwrap();
	fs::write(project.join("hello.fa"), "console.log(42)").unwrap();
	let command = || {
		let mut command = Command::new(project.join("fa"));
		command
			.current_dir(project)
			.env("HOME", project)
			.env("PATH", project)
			.env_remove("FA_JS_RUNTIME");
		command
	};
	let private = moved.join("libexec");
	let bun = ["run", "hello.fa"];
	let native = ["run", "--target=native", "hello.fa"];
	run(&mut command(), &["version"], 0, "fa ");
	run(&mut command(), &["check", "hello.fa"], 0, "");
	tool(&project.join("bun"), "path bun");
	tool(&project.join("node"), "path node");
	tool(&project.join("fa-native"), "path helper");
	tool(&moved.join("bin/fa-native"), "sibling");
	tool(&private.join("unrelated"), "unrelated");
	run(&mut command(), &native, 0, "sibling");
	run(&mut command(), &bun, 0, "path bun");
	symlink("missing", private.join("bun")).unwrap();
	run(&mut command(), &native, 1, "CLI009");
	run(&mut command(), &bun, 1, "CLI005");
	fs::remove_file(private.join("bun")).unwrap();
	tool(&private.join("bun"), "private bun");
	run(&mut command(), &native, 1, "CLI009");
	tool(&private.join("fa-native"), "private helper");
	run(&mut command(), &native, 0, "private helper");
	run(&mut command(), &bun, 0, "private bun");
	run(&mut command(), &["new", "package", "sample"], 0, "");
	let loader = project.join("sample/build/wasm");
	fs::create_dir_all(&loader).unwrap();
	fs::write(loader.join("main.mjs"), "").unwrap();
	let node = project.join("sample/build/node");
	fs::create_dir_all(&node).unwrap();
	fs::write(node.join("main.js"), "").unwrap();
	run(
		&mut command(),
		&["preview", "sample", "--target=node"],
		0,
		"path node",
	);
	let wasm = ["preview", "sample", "--target=wasm"];
	run(&mut command(), &wasm, 0, "private bun");
	fs::rename(moved.join("bin/fa"), moved.join("bin/fa-1")).unwrap();
	symlink("fa-1", moved.join("bin/fa")).unwrap();
	run(&mut command(), &wasm, 0, "private bun");
	fs::rename(moved.join("bin"), moved.join("commands")).unwrap();
	symlink("commands", moved.join("bin")).unwrap();
	run(&mut command(), &wasm, 0, "private bun");
	run(&mut command(), &native, 0, "private helper");
	run(
		command().env("FA_JS_RUNTIME", "node"),
		&wasm,
		0,
		"path node",
	);
	fs::remove_file(private.join("bun")).unwrap();
	run(&mut command(), &bun, 1, "CLI005");
	let missing = run(&mut command(), &wasm, 1, "CLI006");
	assert!(missing.contains("libexec/bun") && missing.contains("FA_JS_RUNTIME"));
	assert!(!missing.contains("build it first"));
	run(
		command().env("FA_JS_RUNTIME", "node"),
		&wasm,
		0,
		"path node",
	);
	run(
		command().env("FA_JS_RUNTIME", "missing"),
		&wasm,
		1,
		"can't start",
	);
	fs::remove_file(loader.join("main.mjs")).unwrap();
	for command in [&mut command(), command().env("FA_JS_RUNTIME", "node")] {
		let absent = run(command, &wasm, 1, "CLI006");
		assert!(absent.contains("build it first") && !absent.contains("FA_JS_RUNTIME"));
	}
	fs::write(loader.join("main.mjs"), "").unwrap();

	// The same binary without an installation retains developer lookup.
	fs::remove_dir_all(private).unwrap();
	run(&mut command(), &native, 0, "sibling");
	fs::remove_file(moved.join("bin/fa-native")).unwrap();
	symlink("bin", moved.join("libexec")).unwrap();
	tool(&moved.join("bin/ld.lld"), "unrelated linker");
	run(&mut command(), &native, 0, "path helper");
	run(&mut command(), &wasm, 0, "path node");
	run(&mut command(), &bun, 0, "path bun");
	fs::remove_file(project.join("node")).unwrap();
	run(&mut command(), &wasm, 0, "path bun");
	fs::create_dir_all(project.join(".bun/bin")).unwrap();
	fs::rename(project.join("bun"), project.join(".bun/bin/bun")).unwrap();
	run(&mut command(), &bun, 0, "path bun");
	run(&mut command(), &wasm, 0, "path bun");
}

#[test]
fn both_commands_require_the_same_installation_entries() {
	let temporary = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
	let project = temporary.path();
	let commands = project.join("debug");
	fs::create_dir(&commands).unwrap();
	fs::hard_link(env!("CARGO_BIN_EXE_fa"), commands.join("fa")).unwrap();
	fs::hard_link(env!("CARGO_BIN_EXE_fa-native"), commands.join("fa-native")).unwrap();
	symlink("debug", project.join("libexec")).unwrap();
	tool(&project.join("node"), "path node");
	run(
		Command::new(commands.join("fa")).current_dir(project),
		&["new", "package", "sample"],
		0,
		"",
	);
	let loader = project.join("sample/build/wasm");
	fs::create_dir_all(&loader).unwrap();
	fs::write(loader.join("main.mjs"), "").unwrap();
	let preview = |name: &str, code, message: &str| {
		run(
			Command::new(commands.join(name))
				.current_dir(project)
				.env("PATH", project)
				.env_remove("FA_JS_RUNTIME"),
			&["preview", "sample", "--target=wasm"],
			code,
			message,
		);
	};
	for name in ["fa", "fa-native"] {
		preview(name, 0, "path node");
	}
	tool(&commands.join("bun"), "private bun");
	symlink("debug", project.join("bin")).unwrap();
	for name in ["fa", "fa-native"] {
		preview(name, 0, "private bun");
		fs::rename(commands.join(name), commands.join(format!("{name}-1"))).unwrap();
		symlink(format!("{name}-1"), commands.join(name)).unwrap();
		preview(name, 0, "private bun");
	}
	fs::hard_link(env!("CARGO_BIN_EXE_fa"), commands.join("other")).unwrap();
	preview("other", 0, "path node");
	fs::remove_file(commands.join("bun")).unwrap();
	preview("fa", 1, "libexec/bun");
	preview("fa-native", 1, "libexec/bun");
	fs::remove_file(commands.join("fa-native")).unwrap();
	preview("fa", 0, "path node");
	tool(&commands.join("bun"), "private bun");
	preview("fa", 0, "private bun");
	preview("fa-native-1", 0, "path node");
}

#[test]
fn packaged_backend_cannot_link_with_build_machine_tools() {
	if !fa_codegen_llvm::llvm_available() {
		return;
	}
	let temporary = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
	let project = temporary.path();
	let private = project.join("real tools");
	symlink("real tools", project.join("libexec")).unwrap();
	fs::create_dir(project.join("bin")).unwrap();
	fs::hard_link(env!("CARGO_BIN_EXE_fa"), project.join("bin/fa")).unwrap();
	symlink("bin/fa", project.join("alias")).unwrap();
	fs::create_dir(&private).unwrap();
	let helper = private.join("fa-native");
	fs::hard_link(env!("CARGO_BIN_EXE_fa-native"), &helper).unwrap();
	fs::write(project.join("hello.fa"), "console.log(42)").unwrap();
	let build = |target: &str, tool: &str| {
		run(
			Command::new(project.join("alias"))
				.current_dir(project)
				.env("FA_CACHE", project.join("cache")),
			&["build", &format!("--target={target}"), "hello.fa"],
			1,
			&private.join(tool).display().to_string(),
		);
	};
	for (target, tool) in [
		("native", "ld.lld"),
		("native-freestanding", "ld.lld"),
		("wasm", "wasm-ld"),
	] {
		build(target, tool);
	}
	// The helper and its tools stay together even if the helper has a versioned name.
	fs::rename(&helper, private.join("fa-native-1")).unwrap();
	symlink("fa-native-1", &helper).unwrap();
	build("native", "ld.lld");
	build("wasm", "wasm-ld");
	symlink(llvm_tool("wasm-ld"), private.join("wasm-ld")).unwrap();
	tool(&private.join("bun"), "private bun");
	tool(&project.join("node"), "path node");
	run(
		Command::new(project.join("alias"))
			.current_dir(project)
			.env("FA_CACHE", project.join("cache"))
			.env("PATH", project)
			.env_remove("FA_JS_RUNTIME"),
		&["run", "--target=wasm", "hello.fa"],
		0,
		"private bun",
	);
	fs::write(private.join("ld.lld"), "").unwrap();
	build("native", "ld.lld");
}

#[test]
#[cfg(target_os = "linux")]
fn hosted_link_uses_the_bundled_linker_even_when_a_competitor_works() {
	if !fa_codegen_llvm::llvm_available() {
		return;
	}
	let temporary = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
	let project = temporary.path();
	let root = project.join("another:prefix with spaces");
	let tools = root.join("real tools");
	fs::create_dir_all(root.join("bin")).unwrap();
	fs::create_dir(&tools).unwrap();
	symlink("real tools", root.join("libexec")).unwrap();
	fs::hard_link(env!("CARGO_BIN_EXE_fa"), root.join("bin/fa")).unwrap();
	fs::hard_link(env!("CARGO_BIN_EXE_fa-native"), tools.join("fa-native")).unwrap();
	symlink(root.join("bin/fa"), project.join("fa")).unwrap();
	fs::write(project.join("hello.fa"), "console.log(42)").unwrap();
	let forward = |path: &Path, marker: &str| {
		fs::write(
			path,
			format!("#!/bin/sh\necho {marker} >> \"$MARKERS\"\nexec \"$LINKER\" \"$@\"\n"),
		)
		.unwrap();
		fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
	};
	forward(&tools.join("ld.lld"), "private");
	forward(&project.join("ld.lld"), "path");
	forward(&project.join("real-ld"), "compiler");
	let markers = project.join("markers");
	let search = std::env::join_paths(
		std::iter::once(project.to_owned())
			.chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
	)
	.unwrap();
	let mut command = Command::new(project.join("fa"));
	command
		.current_dir(project)
		.env("FA_JIT", "0")
		.env("FA_CACHE", project.join("cache"))
		.env("PATH", search)
		.env("COMPILER_PATH", project)
		.env("TMPDIR", &root)
		.env("MARKERS", &markers)
		.env("LINKER", llvm_tool("ld.lld"));
	run(
		&mut command,
		&["run", "--target=native", "hello.fa"],
		0,
		"42",
	);
	let scratch = project.join("scratch");
	fs::create_dir(&scratch).unwrap();
	for directory in [&scratch, &project.join("hello.fa")] {
		let error = run(
			Command::new(project.join("fa"))
				.current_dir(project)
				.env("TMPDIR", directory)
				.env("CC", "/bin/false"),
			&["build", "--target=native", "hello.fa"],
			1,
			"failed",
		);
		assert!(fs::read_dir(&scratch).unwrap().next().is_none());
		if directory != &scratch {
			assert!(
				error.contains("real tools/ld.lld") && error.contains("Not a directory"),
				"{error}"
			);
		}
	}
	assert_eq!(fs::read_to_string(markers).unwrap(), "private\n");
}
