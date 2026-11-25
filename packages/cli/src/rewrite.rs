//! Rewriting a source file with its fixes (`fa check --fix`), never damaging
//! it: the file is replaced only when it is still the text that was
//! analysed, through a temporary file next to it and an atomic rename, so
//! that a failed write leaves the original byte for byte.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

/// Replaces `path` with `fixed` when it still holds `analysed`. Refuses a
/// symbolic link, a file outside `root` (the project's folder, canonical)
/// or reached through a link, a read-only file, and a file that changed
/// since it was analysed (the newer version is kept). The file is compared
/// again just before the rename; a save that lands between that comparison
/// and the rename (a few system calls) is not detected.
pub(crate) fn replace_file(
	path: &Path,
	root: &Path,
	analysed: &str,
	fixed: &str,
) -> Result<(), String> {
	let shown = path.display();
	let metadata = fs::symlink_metadata(path).map_err(|error| format!("{shown}: {error}"))?;
	if metadata.file_type().is_symlink() || !metadata.is_file() {
		return Err(format!(
			"{shown}: not a plain file (a symbolic link?): not edited"
		));
	}
	let canonical = fs::canonicalize(path).map_err(|error| format!("{shown}: {error}"))?;
	if canonical != path || !canonical.starts_with(root) {
		return Err(format!(
			"{shown}: outside the project or reached through a symbolic link: not edited"
		));
	}
	if metadata.permissions().readonly() {
		return Err(format!("{shown}: the file is read-only: not edited"));
	}
	let changed =
		|| format!("{shown}: changed while it was checked: kept, run `fa check --fix` again");
	if !holds(path, &metadata, analysed) {
		return Err(changed());
	}
	let temporary = write_temporary(path, &metadata, fixed)
		.map_err(|error| format!("{shown}: can't write the fixed file: {error}"))?;
	if !holds(path, &metadata, analysed) {
		let _ = fs::remove_file(&temporary);
		return Err(changed());
	}
	fs::rename(&temporary, path).map_err(|error| {
		let _ = fs::remove_file(&temporary);
		format!("{shown}: can't replace the file: {error}")
	})
}

/// Whether the file at `path` is still the same file (device, inode) and
/// holds `text`.
fn holds(path: &Path, metadata: &fs::Metadata, text: &str) -> bool {
	let Ok(mut file) = File::open(path) else {
		return false;
	};
	let Ok(now) = file.metadata() else {
		return false;
	};
	let mut bytes = Vec::with_capacity(text.len());
	identity(&now) == identity(metadata)
		&& file.read_to_end(&mut bytes).is_ok()
		&& bytes == text.as_bytes()
}

/// The device and inode of a file (on Unix; elsewhere the bytes decide).
fn identity(metadata: &fs::Metadata) -> (u64, u64) {
	#[cfg(unix)]
	{
		use std::os::unix::fs::MetadataExt;
		(metadata.dev(), metadata.ino())
	}
	#[cfg(not(unix))]
	{
		let _ = metadata;
		(0, 0)
	}
}

/// Writes `text` into a new file next to `path`, with its permissions, and
/// returns its path; removed again on a failure.
fn write_temporary(
	path: &Path,
	metadata: &fs::Metadata,
	text: &str,
) -> std::io::Result<std::path::PathBuf> {
	static COUNTER: AtomicU32 = AtomicU32::new(0);
	let name = path.file_name().unwrap_or_default().to_string_lossy();
	let temporary = path.with_file_name(format!(
		".{name}.fix-{}-{}",
		std::process::id(),
		COUNTER.fetch_add(1, Ordering::Relaxed)
	));
	let written = (|| {
		let mut file = OpenOptions::new()
			.write(true)
			.create_new(true)
			.open(&temporary)?;
		file.write_all(text.as_bytes())?;
		file.set_permissions(metadata.permissions())?;
		file.sync_all()
	})();
	match written {
		Ok(()) => Ok(temporary),
		Err(error) => {
			let _ = fs::remove_file(&temporary);
			Err(error)
		}
	}
}

#[cfg(test)]
mod tests {
	use std::os::unix::fs::PermissionsExt;

	use super::*;

	/// A scratch folder, canonical, with `main.fa` holding `text`.
	fn scratch(name: &str, text: &str) -> std::path::PathBuf {
		let directory =
			std::env::temp_dir().join(format!("fa-rewrite-{name}-{}", std::process::id()));
		let _ = fs::remove_dir_all(&directory);
		fs::create_dir_all(&directory).unwrap();
		fs::write(directory.join("main.fa"), text).unwrap();
		fs::canonicalize(&directory).unwrap()
	}

	#[test]
	fn a_file_is_replaced_with_its_permissions() {
		let root = scratch("replaced", "old");
		let path = root.join("main.fa");
		fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
		replace_file(&path, &root, "old", "new").unwrap();
		assert_eq!(fs::read_to_string(&path).unwrap(), "new");
		assert_eq!(
			fs::metadata(&path).unwrap().permissions().mode() & 0o777,
			0o640
		);
		assert_eq!(
			fs::read_dir(&root).unwrap().count(),
			1,
			"no temporary file left"
		);
		// changed since the check: the newer text is kept
		let error = replace_file(&path, &root, "old", "newer").unwrap_err();
		assert!(error.contains("changed while it was checked"), "{error}");
		assert_eq!(fs::read_to_string(&path).unwrap(), "new");
		fs::remove_dir_all(&root).unwrap();
	}

	/// A write that fails leaves the original byte for byte (here the folder
	/// is read-only: the temporary file can't be created).
	#[test]
	fn a_failed_write_leaves_the_original() {
		let root = scratch("failed", "old");
		let path = root.join("main.fa");
		fs::set_permissions(&root, fs::Permissions::from_mode(0o555)).unwrap();
		let result = replace_file(&path, &root, "old", "new");
		fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
		assert!(result.is_err());
		assert_eq!(fs::read_to_string(&path).unwrap(), "old");
		assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
		fs::remove_dir_all(&root).unwrap();
	}

	#[test]
	fn links_files_outside_the_root_and_read_only_files_are_refused() {
		let root = scratch("refused", "old");
		let outside = scratch("outside", "old");
		let link = root.join("link.fa");
		std::os::unix::fs::symlink(outside.join("main.fa"), &link).unwrap();
		assert!(replace_file(&link, &root, "old", "new").is_err());
		assert!(replace_file(&outside.join("main.fa"), &root, "old", "new").is_err());
		let path = root.join("main.fa");
		fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
		assert!(replace_file(&path, &root, "old", "new").is_err());
		assert_eq!(fs::read_to_string(outside.join("main.fa")).unwrap(), "old");
		assert_eq!(fs::read_to_string(&path).unwrap(), "old");
		fs::remove_dir_all(&root).unwrap();
		fs::remove_dir_all(&outside).unwrap();
	}
}
