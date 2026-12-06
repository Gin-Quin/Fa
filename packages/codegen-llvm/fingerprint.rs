//! The fingerprints of the backend's code that key the object caches
//! (`build.rs`; tested by `tests/object_cache.rs`).

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// Every file of the backend, the build script and the workspace's
/// `Cargo.lock` (the versions of inkwell and llvm-sys): the caches of units
/// and of the runtime are keyed by facts, not by bitcode, so any edit of the
/// backend invalidates them.
pub const BACKEND: &[&str] = &[
	"src",
	"shim",
	"runtime",
	"build.rs",
	"fingerprint.rs",
	"../../Cargo.lock",
];

/// The code that turns a verified module into an object: the pre- and
/// post-passes, the pipelines, the target machines, the object writer, the
/// shim and the keys themselves. The cache of whole modules hashes the
/// module's bitcode, which holds what the lowering and the runtime made.
pub const EMISSION: &[&str] = &[
	"src/compile.rs",
	"src/optimize.rs",
	"src/options.rs",
	"src/target.rs",
	"src/split.rs",
	"src/units.rs",
	"shim",
	"build.rs",
	"fingerprint.rs",
	"../../Cargo.lock",
];

/// A hash of the files under `paths` (files or folders relative to `root`)
/// with their relative paths.
pub fn fingerprint(root: &Path, paths: &[&str]) -> u64 {
	let mut files = Vec::new();
	for path in paths {
		collect_files(&root.join(path), &mut files);
	}
	files.sort();
	let mut hasher = std::hash::DefaultHasher::new();
	for file in files {
		file.strip_prefix(root).unwrap_or(&file).hash(&mut hasher);
		std::fs::read(&file)
			.unwrap_or_else(|error| panic!("cannot read {}: {error}", file.display()))
			.hash(&mut hasher);
	}
	hasher.finish()
}

fn collect_files(path: &Path, files: &mut Vec<PathBuf>) {
	if !path.is_dir() {
		files.push(path.to_path_buf());
		return;
	}
	let entries = std::fs::read_dir(path)
		.unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
	for entry in entries {
		collect_files(&entry.expect("a folder entry").path(), files);
	}
}
