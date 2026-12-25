//! Builds the runtime of native programs as an archive, which this crate contains, and records
//! the target and the LLVM tools of this `rustc`.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
	let packages = PathBuf::from(variable("CARGO_MANIFEST_DIR")).join("..");
	let runtime = packages.join("native-runtime");
	for package in [&runtime, &packages.join("operations")] {
		for changed in [package.join("src"), package.join("Cargo.toml")] {
			println!("cargo::rerun-if-changed={}", changed.display());
		}
	}
	let manifest = packages.join("../Cargo.toml");
	for (name, features) in [
		("RUNTIME", "program"),
		("CHECKED_RUNTIME", "program,checked"),
	] {
		let archive = build(&manifest, name, features);
		println!("cargo::rustc-env=FA_{name}={}", archive.display());
	}
	println!("cargo::rustc-env=FA_TARGET={}", variable("TARGET"));
	println!("cargo::rustc-env=FA_LLVM_TOOLS={}", llvm_tools().display());
}

fn variable(name: &str) -> String {
	env::var(name).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn build(manifest: &Path, name: &str, features: &str) -> PathBuf {
	let folder = PathBuf::from(variable("OUT_DIR")).join(name.to_lowercase());
	let status = Command::new(variable("CARGO"))
		.args(["rustc", "--package", "fa-native-runtime", "--lib"])
		.args(["--profile", "native-runtime", "--crate-type", "staticlib"])
		.args(["--features", features, "--manifest-path"])
		.arg(manifest)
		.arg("--target-dir")
		.arg(&folder)
		// The runtime is compiled as itself, also when this build is one of Clippy.
		.env_remove("RUSTC_WORKSPACE_WRAPPER")
		.env_remove("CARGO_ENCODED_RUSTFLAGS")
		.status()
		.expect("cargo runs");
	assert!(status.success(), "the native runtime does not compile");
	folder.join("native-runtime/libfa_native_runtime.a")
}

fn llvm_tools() -> PathBuf {
	let output = Command::new(variable("RUSTC"))
		.args(["--print", "target-libdir"])
		.output()
		.expect("rustc runs");
	let libraries = String::from_utf8(output.stdout).expect("a path");
	Path::new(libraries.trim()).with_file_name("bin")
}
