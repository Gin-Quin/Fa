//! Package boundaries, source selection and test discovery. Only the
//! selected script or test joins the importable modules of its roots.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use fa_codebase_parser::{Codebase, FileKind, Root, SourceFile, discover, scan_workspace};

use crate::configuration::{FIRST_TARGET, Workspace};
use crate::dependencies::Libraries;
use crate::{Configuration, Project, Target};

#[derive(Debug)]
pub struct Package {
	pub directory: PathBuf,
	pub config: Configuration,
	codebase: Codebase,
	libraries: Libraries,
}

/// An explicit directory, the nearest package or the workspace's packages
/// by declared name. Outside a project the CLI keeps its standalone mode. Without a target, each
/// package is for the first one that it names.
pub fn packages(
	start: &Path,
	selected: Option<&str>,
	target: impl Into<Option<Target>>,
) -> Result<Option<Vec<Package>>, String> {
	let target = target.into();
	let found = discover(start);
	if let Some(path) = selected.map(|path| start.join(path))
		&& path.join("package.fa").is_file()
	{
		let path = path.canonicalize().map_err(|error| error.to_string())?;
		let workspace = discover(&path).workspace;
		return Package::load(path, workspace.as_deref(), target)
			.map(|package| Some(vec![package]));
	}
	if let Some(path) = found.package
		&& (selected.is_none() || found.workspace.is_none())
	{
		let package = Package::load(path, found.workspace.as_deref(), target)?;
		if let Some(name) = selected
			&& name != package.config.name
		{
			return Err(format!("error[CLI004]: no package named `{name}`"));
		}
		return Ok(Some(vec![package]));
	}
	let Some(workspace) = found.workspace else {
		return Ok(None);
	};
	let first = target.unwrap_or(FIRST_TARGET);
	let defaults = Workspace::load(Some(&workspace), first)?;
	let found = scan_workspace(&workspace).map_err(|error| error.to_string())?;
	if let Some(path) = found.nested.first() {
		return Err(nested(path));
	}
	if found.packages.is_empty() && workspace.join("dependencies.fa").is_file() {
		crate::dependencies::check(&workspace)?;
	}
	let mut all = BTreeMap::new();
	for directory in found.packages {
		let config = defaults.package(&directory)?;
		let config = match target {
			Some(_) => config,
			None => config.for_its_target(&directory, Some(&workspace))?,
		};
		let name = config.name.clone();
		if all.insert(name.clone(), (directory, config)).is_some() {
			return Err(format!(
				"error[CFG004]: two packages of the workspace are named `{name}`"
			));
		}
	}
	if let Some(name) = selected {
		let Some((directory, config)) = all.remove(name) else {
			return Err(format!(
				"error[CLI004]: the workspace has no package named `{name}`"
			));
		};
		return Ok(Some(vec![Package::configured(directory, config)?]));
	}
	all.into_values()
		.map(|(directory, config)| Package::configured(directory, config))
		.collect::<Result<_, _>>()
		.map(Some)
}

fn nested(path: &Path) -> String {
	format!(
		"{}: error[CFG006]: packages cannot be nested",
		path.display()
	)
}

impl Package {
	fn load(
		directory: PathBuf,
		workspace: Option<&Path>,
		target: Option<Target>,
	) -> Result<Self, String> {
		let config = Configuration::load(&directory, workspace, target)?;
		Self::configured(directory, config)
	}

	fn configured(directory: PathBuf, config: Configuration) -> Result<Self, String> {
		let codebase = Codebase::scan_package(&directory).map_err(|error| error.to_string())?;
		if let Some(file) = codebase
			.files
			.iter()
			.find(|file| file.path.ends_with("/package.fa"))
		{
			return Err(nested(&directory.join(&file.path)));
		}
		if directory
			.parent()
			.is_some_and(|parent| discover(parent).package.is_some())
		{
			return Err(nested(&directory.join("package.fa")));
		}
		let libraries = Libraries::load(&directory, config.target)?;
		Ok(Self {
			libraries,
			directory,
			config,
			codebase,
		})
	}

	/// The package for each of its other targets, after the one that it is for. An application that
	/// displays a component is a page, unless the package names its targets.
	pub fn for_other_targets(&self) -> Result<Vec<Self>, String> {
		if !self.config.names_targets()
			&& let Some(entry) = self.application()?
			&& self.project(entry)?.target_alone() == self.config.target
		{
			return Ok(Vec::new());
		}
		let targets = self.config.known_targets().into_iter();
		let others = targets.filter(|&target| target != self.config.target);
		others.map(|target| self.for_target(target)).collect()
	}

	/// The package that runs its scripts and its tests: a page runs none.
	pub fn for_scripts(&self) -> Result<Option<Self>, String> {
		let is_page = self.config.target == Target::Web;
		is_page.then(|| self.for_target(Target::Bun)).transpose()
	}

	fn for_target(&self, target: Target) -> Result<Self, String> {
		let workspace = discover(&self.directory).workspace;
		Self::load(self.directory.clone(), workspace.as_deref(), Some(target))
	}

	/// A file outside the package's source roots remains a standalone program.
	pub fn containing(
		path: &Path,
		target: impl Into<Option<Target>>,
	) -> Result<Option<(Self, String)>, String> {
		let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
		let Some(parent) = path.parent() else {
			return Ok(None);
		};
		let found = discover(parent);
		let Some(directory) = found.package else {
			return Ok(None);
		};
		let relative = path
			.strip_prefix(&directory)
			.expect("ancestor")
			.to_string_lossy()
			.replace('\\', "/");
		if !relative.starts_with("library/")
			&& !relative.starts_with("application/")
			&& !relative.starts_with("scripts/")
		{
			return Ok(None);
		}
		Ok(Some((
			Self::load(directory, found.workspace.as_deref(), target.into())?,
			relative,
		)))
	}

	fn file(&self, path: &str) -> Result<&SourceFile, String> {
		let index = self
			.codebase
			.file_by_path(path)
			.ok_or_else(|| format!("no source file {}", self.directory.join(path).display()))?;
		Ok(&self.codebase.files[index])
	}

	pub fn application(&self) -> Result<Option<&str>, String> {
		if !self
			.codebase
			.files
			.iter()
			.any(|file| file.root == Root::Application && file.kind == FileKind::Module)
		{
			return Ok(None);
		}
		let path = &self.config.entry;
		if !self
			.file(path)
			.is_ok_and(|file| file.root == Root::Application && file.kind == FileKind::Module)
		{
			return Err(format!(
				"package `{}` has no application entry at `{path}`",
				self.config.name
			));
		}
		Ok(Some(path))
	}

	pub fn scripts(&self) -> Vec<&str> {
		self.codebase
			.files
			.iter()
			.filter(|file| file.root == Root::Scripts && file.kind == FileKind::Program)
			.map(|file| file.path.as_str())
			.collect()
	}

	pub fn tests(&self) -> Vec<&str> {
		self.test_files()
			.filter(|path| {
				self.config
					.include
					.iter()
					.any(|pattern| matches_glob(pattern, path))
			})
			.collect()
	}

	fn test_files(&self) -> impl Iterator<Item = &str> {
		self.codebase
			.files
			.iter()
			.filter(|file| {
				matches!(file.root, Root::Application | Root::Library)
					&& file.kind == FileKind::Test
			})
			.map(|file| file.path.as_str())
	}

	/// Any module checks the entire library without invoking an export.
	pub fn library(&self) -> Option<&str> {
		self.codebase
			.files
			.iter()
			.find(|file| {
				file.root == Root::Library
					&& matches!(file.kind, FileKind::Module | FileKind::Foreign)
			})
			.map(|file| file.path.as_str())
	}

	pub fn check_entries(&self) -> Result<Vec<&str>, String> {
		// Scripts compile separately. Check their shared name table before
		// checking each entry and the modules it uses.
		if let Some(issue) = self
			.codebase
			.diagnostics
			.iter()
			.find(|issue| self.codebase.files[issue.file].root == Root::Scripts)
		{
			return Err(format!(
				"{}: error[{}]: {}",
				self.directory.join(&issue.path).display(),
				issue.code,
				issue.message
			));
		}
		let main = self.application()?.or_else(|| self.library());
		Ok(main
			.into_iter()
			.chain(self.scripts())
			.chain(self.test_files())
			.collect())
	}

	/// All scripts share a name table. The checker selects which of the
	/// other scripts this entry uses as modules. The entries of one root have the same table,
	/// so that a session can check their modules once.
	pub fn project(&self, path: &str) -> Result<Project, String> {
		let source = self.file(path)?;
		let modules = self.codebase.files.iter().filter(|file| {
			file.path == path
				|| (source.root == Root::Scripts
					&& file.root == Root::Scripts
					&& file.kind == FileKind::Program)
				|| ((file.kind.is_shared() || file.kind == FileKind::Test)
					&& (file.root == Root::Library || file.root == source.root))
		});
		let mut codebase = self
			.libraries
			.codebase(&self.config.name, modules.map(|file| file.path.as_str()));
		let entry = codebase.file_by_path(path).expect("selected source");
		for file in &mut codebase.files {
			if file.path != path && file.kind == FileKind::Program {
				file.kind = FileKind::Module;
			}
		}
		if source.root == Root::Application && path == self.config.entry {
			codebase.files[entry].kind = FileKind::Program;
		}
		codebase.renderer.clone_from(&self.config.renderer);
		let settings = std::iter::once(&self.config.settings).chain(&self.libraries.settings);
		let settings: Vec<_> = settings.cloned().collect();
		let directories = &self.libraries.directories;
		let mut linked = fa_ir::Libraries::default();
		for (settings, directory) in settings.iter().zip(directories) {
			let list = |name| settings.object("build").and_then(|build| build.list(name));
			linked.names.extend(list("link").unwrap_or_default());
			let folders = list("libraryPaths").unwrap_or_default().into_iter();
			let folders = folders.map(|path| directory.join(path).to_string_lossy().into_owned());
			linked.folders.extend(folders);
		}
		Project::load_from(codebase, entry, settings, |file| {
			directories[file.package].join(&file.path)
		})
		.map(|project| project.linking(linked))
		.map_err(|error| format!("cannot read {path}: {error}"))
	}
}

/// Match one path segment at a time. A double star consumes any number
/// of segments, including zero. The reachable prefixes avoid backtracking.
fn matches_glob(pattern: &str, path: &str) -> bool {
	fn matches<T: Copy + Eq>(
		pattern: impl Iterator<Item = T>,
		value: impl Iterator<Item = T>,
		star: T,
		equal: impl Fn(T, T) -> bool,
	) -> bool {
		let parts: Vec<_> = value.collect();
		let mut matched = vec![false; parts.len() + 1];
		matched[0] = true;
		for part in pattern {
			if part == star {
				for i in 1..matched.len() {
					matched[i] |= matched[i - 1];
				}
			} else {
				for i in (1..matched.len()).rev() {
					matched[i] = matched[i - 1] && equal(part, parts[i - 1]);
				}
				matched[0] = false;
			}
		}
		matched[parts.len()]
	}
	matches(
		pattern.split('/'),
		path.split('/'),
		"**",
		|pattern, segment| {
			matches(pattern.chars(), segment.chars(), '*', |a, b| {
				a == '?' || a == b
			})
		},
	)
}
