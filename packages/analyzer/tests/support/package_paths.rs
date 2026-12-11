//! The path a test gives the compiler for a program it generates under the
//! workspace (`target/tmp`), shared with `#[path]` by the LLVM tests and the
//! CLI harnesses: the module names its file in its run-time messages, so a
//! path from the package's folder (where `cargo test` and
//! `scripts/test-workspace.sh` run the test binaries) names no bench, and the
//! object cache the benches share serves them all.

use std::path::{Path, PathBuf};

/// `path` from the package's folder when it is under the workspace.
pub fn from_package(path: &Path) -> PathBuf {
	let package = Path::new(env!("CARGO_MANIFEST_DIR"));
	let workspace = package.parent().and_then(Path::parent).unwrap_or(package);
	path.strip_prefix(workspace).map_or_else(
		|_| path.to_path_buf(),
		|inside| Path::new("../..").join(inside),
	)
}
