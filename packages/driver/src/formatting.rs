//! Source selection for formatting. A broken configuration still needs
//! formatting, so only project markers and folder names guide this walk.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use fa_codebase_parser::{SKIPPED_FOLDERS, discover};

pub fn format_sources(start: &Path, paths: &[String]) -> Result<Vec<String>, String> {
	let mut files = BTreeSet::new();
	let mut roots: Vec<_> = paths.iter().map(|path| start.join(path)).collect();
	if roots.is_empty() {
		let project = discover(start);
		let root = project
			.package_or_workspace()
			.ok_or("`fa format` needs a file")?;
		roots.push(root.to_path_buf());
	}
	for root in roots {
		if root
			.ancestors()
			.take_while(|path| *path != start)
			.any(Path::is_symlink)
		{
			return Err(format!(
				"cannot format through a symbolic link at {}",
				root.display()
			));
		}
		if root.is_dir() {
			collect(&root, Scope::of(&root), &mut files)
				.map_err(|error| format!("cannot scan {}: {error}", root.display()))?;
		} else {
			files.insert(root);
		}
	}
	files
		.into_iter()
		.map(|file| {
			let name = file.strip_prefix(start).unwrap_or(&file);
			name.to_str()
				.map(String::from)
				.ok_or_else(|| format!("non-UTF-8 path {}", file.display()))
		})
		.collect()
}

#[derive(Clone, Copy)]
enum Scope {
	Workspace,
	Members,
	Package,
	Sources,
}

impl Scope {
	fn of(root: &Path) -> Self {
		let found = discover(root);
		match (found.package.as_deref(), found.workspace.as_deref()) {
			(Some(package), _) if root == package => Self::Package,
			(None, Some(workspace)) if root == workspace => Self::Workspace,
			(None, Some(workspace)) if root.starts_with(workspace.join("packages")) => {
				Self::Members
			}
			_ => Self::Sources,
		}
	}

	fn child(self, path: &Path, name: &str) -> Option<Self> {
		if SKIPPED_FOLDERS.contains(&name)
			|| matches!(name, "vendor" | "vendored" | "dependencies" | "dist")
			|| path.join("workspace.fa").is_file()
		{
			return None;
		}
		let package = path.join("package.fa").is_file();
		match (self, name) {
			(Self::Members, _) | (Self::Workspace, "packages") => Some(if package {
				Self::Package
			} else {
				Self::Members
			}),
			(Self::Package, "library" | "application" | "scripts") | (Self::Sources, _)
				if !package =>
			{
				Some(Self::Sources)
			}
			_ => None,
		}
	}
}

fn collect(root: &Path, scope: Scope, files: &mut BTreeSet<PathBuf>) -> io::Result<()> {
	for entry in fs::read_dir(root)? {
		let entry = entry?;
		let name = entry.file_name();
		let name = name.to_string_lossy();
		if name.starts_with('.') {
			continue;
		}
		// DirEntry reports the link itself, never the type of its target.
		let kind = entry.file_type()?;
		if kind.is_file() && !matches!(scope, Scope::Members) && name.ends_with(".fa") {
			files.insert(entry.path());
		} else if kind.is_dir()
			&& let Some(child) = scope.child(&entry.path(), &name)
		{
			collect(&entry.path(), child, files)?;
		}
	}
	Ok(())
}
