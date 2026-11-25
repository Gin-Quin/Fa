//! Rewriting a source file with its fixes (`fa check --fix`), in place and
//! through one file descriptor, with a backup (as `gofmt -w` does): the
//! inode, its owner, group, permissions, access lists and hard links stay,
//! and an editor that saved by replacing the file keeps its save (the
//! descriptor still points at the old inode). The one gap: another process
//! writing the same inode between our read and our write.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};

/// Replaces the text of `path` with `fixed` when it still holds `analysed`.
/// Refuses a symbolic link, anything but a regular file, a file whose
/// canonical path is not `path` under `root` (the project's folder,
/// canonical), a file that can't be opened for writing, and a file that
/// changed since it was analysed (the newer version is kept).
pub(crate) fn replace_file(
	path: &Path,
	root: &Path,
	analysed: &str,
	fixed: &str,
) -> Result<(), String> {
	let shown = path.display();
	let canonical = fs::canonicalize(path).map_err(|error| format!("{shown}: {error}"))?;
	if canonical != path || !canonical.starts_with(root) {
		return Err(format!(
			"{shown}: outside the project or reached through a symbolic link: not edited"
		));
	}
	let mut file = open_without_following(path)
		.map_err(|error| format!("{shown}: can't be opened for writing ({error}): not edited"))?;
	let metadata = file
		.metadata()
		.map_err(|error| format!("{shown}: {error}"))?;
	if !metadata.is_file() {
		return Err(format!("{shown}: not a regular file: not edited"));
	}
	let mut original = Vec::with_capacity(analysed.len());
	file.read_to_end(&mut original)
		.map_err(|error| format!("{shown}: {error}"))?;
	if original != analysed.as_bytes() {
		return Err(format!(
			"{shown}: changed while it was checked: kept, run `fa check --fix` again"
		));
	}
	let backup = create_backup(path, &original)
		.map_err(|error| format!("{shown}: can't write a backup next to it: {error}"))?;
	match overwrite(&mut file, fixed.as_bytes()) {
		Ok(()) => {
			let _ = fs::remove_file(&backup);
			Ok(())
		}
		Err(error) => match overwrite(&mut file, &original) {
			Ok(()) => {
				let _ = fs::remove_file(&backup);
				Err(format!(
					"{shown}: can't write the fixed text ({error}): kept"
				))
			}
			Err(_) => Err(format!(
				"{shown}: can't write the fixed text ({error}), nor restore it: its text is in `{}`",
				backup.display()
			)),
		},
	}
}

/// Opens a file for reading and writing, never through a symbolic link.
fn open_without_following(path: &Path) -> io::Result<File> {
	let mut options = OpenOptions::new();
	options.read(true).write(true);
	#[cfg(unix)]
	{
		use std::os::unix::fs::OpenOptionsExt;
		options.custom_flags(libc::O_NOFOLLOW);
	}
	options.open(path)
}

/// Replaces the content of an open file: truncated, written, flushed.
fn overwrite(file: &mut File, bytes: &[u8]) -> io::Result<()> {
	file.set_len(0)?;
	file.rewind()?;
	file.write_all(bytes)?;
	file.sync_all()
}

/// Creates a backup of `bytes` next to `path`: a new file (never one that
/// exists), readable by its owner only, flushed to disk.
fn create_backup(path: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
	let mut options = OpenOptions::new();
	options.write(true).create_new(true);
	#[cfg(unix)]
	{
		use std::os::unix::fs::OpenOptionsExt;
		options.mode(0o600);
	}
	for attempt in 0..100 {
		let backup = path.with_file_name(format!(".fa-backup-{}-{attempt}", std::process::id()));
		let mut file = match options.open(&backup) {
			Ok(file) => file,
			Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
			Err(error) => return Err(error),
		};
		// from here on, the file is this run's
		let written = file.write_all(bytes).and_then(|()| file.sync_all());
		return match written {
			Ok(()) => Ok(backup),
			Err(error) => {
				let _ = fs::remove_file(&backup);
				Err(error)
			}
		};
	}
	Err(io::Error::new(
		io::ErrorKind::AlreadyExists,
		"no free name for a backup",
	))
}

#[cfg(test)]
mod tests {
	use std::os::unix::fs::PermissionsExt;

	use super::*;

	/// A scratch folder, canonical, with `main.fa` holding `text`.
	fn scratch(name: &str, text: &str) -> PathBuf {
		let directory =
			std::env::temp_dir().join(format!("fa-rewrite-{name}-{}", std::process::id()));
		let _ = fs::remove_dir_all(&directory);
		fs::create_dir_all(&directory).unwrap();
		fs::write(directory.join("main.fa"), text).unwrap();
		fs::canonicalize(&directory).unwrap()
	}

	/// The file is rewritten in place: same inode, same permissions, the
	/// hard links see the new text, no file is left next to it.
	#[test]
	fn a_file_is_rewritten_in_place() {
		use std::os::unix::fs::MetadataExt;
		let root = scratch("replaced", "old");
		let path = root.join("main.fa");
		fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
		fs::hard_link(&path, root.join("link.fa")).unwrap();
		let inode = fs::metadata(&path).unwrap().ino();
		replace_file(&path, &root, "old", "new").unwrap();
		assert_eq!(fs::read_to_string(&path).unwrap(), "new");
		assert_eq!(fs::read_to_string(root.join("link.fa")).unwrap(), "new");
		let metadata = fs::metadata(&path).unwrap();
		assert_eq!((metadata.ino(), metadata.mode() & 0o777), (inode, 0o640));
		assert_eq!(fs::read_dir(&root).unwrap().count(), 2, "no backup left");
		// changed since the check: the newer text is kept
		let error = replace_file(&path, &root, "old", "newer").unwrap_err();
		assert!(error.contains("changed while it was checked"), "{error}");
		assert_eq!(fs::read_to_string(&path).unwrap(), "new");
		fs::remove_dir_all(&root).unwrap();
	}

	/// A backup name already taken is never deleted: another name is used.
	#[test]
	fn a_backup_never_replaces_an_existing_file() {
		let root = scratch("collision", "old");
		let taken = root.join(format!(".fa-backup-{}-0", std::process::id()));
		fs::write(&taken, "unrelated bytes").unwrap();
		replace_file(&root.join("main.fa"), &root, "old", "new").unwrap();
		assert_eq!(fs::read_to_string(&taken).unwrap(), "unrelated bytes");
		assert_eq!(fs::read_to_string(root.join("main.fa")).unwrap(), "new");
		fs::remove_dir_all(&root).unwrap();
	}

	/// No backup can be written (read-only folder): the file is untouched.
	#[test]
	fn without_a_backup_the_file_is_untouched() {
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
	fn links_files_outside_the_root_and_unwritable_files_are_refused() {
		let root = scratch("refused", "old");
		let outside = scratch("outside", "old");
		let link = root.join("link.fa");
		std::os::unix::fs::symlink(outside.join("main.fa"), &link).unwrap();
		assert!(replace_file(&link, &root, "old", "new").is_err());
		assert!(replace_file(&outside.join("main.fa"), &root, "old", "new").is_err());
		let path = root.join("main.fa");
		// readable by the group only: the owner can't write it
		fs::set_permissions(&path, fs::Permissions::from_mode(0o460)).unwrap();
		assert!(replace_file(&path, &root, "old", "new").is_err());
		fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
		assert_eq!(fs::read_to_string(outside.join("main.fa")).unwrap(), "old");
		assert_eq!(fs::read_to_string(&path).unwrap(), "old");
		fs::remove_dir_all(&root).unwrap();
		fs::remove_dir_all(&outside).unwrap();
	}
}
