//! The module graph of a codebase (advanced brief §15.1–§15.3): the files of
//! a standalone program or of a package, and the **name table** of each
//! folder.
//!
//! A codebase is built from the relative paths of its `.fa` files
//! ([`Codebase::from_paths`]), read from the disk by [`Codebase::scan_package`]
//! and [`Codebase::scan_standalone`], or given directly (the `-- file:`
//! sections of the analyzer's multi-file cases). Nothing is parsed here: a
//! name table only knows the names of the files and folders.
//!
//! - A `.fa` file is named by its file name without `.fa` (and without
//!   `.foreign.fa`); a `*.test.fa` file is never a name.
//! - A folder containing `.fa` files is a namespace; a `(group)` folder is
//!   not: its entries merge into its parent's table, recursively.
//! - Invalid names (`MOD001`), names that differ only by case (`MOD002`) and
//!   two entries with the same name (`MOD003`) are [`ScanDiagnostic`]s.
//!
//! [`Codebase::lookup`] selects a namespace available in the file's context.
//! [`Codebase::member`] looks up one component in exactly that table.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The shape of a codebase.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub enum Layout {
	/// A standalone file and the files and folders next to it.
	Standalone,
	/// A package: `package.fa`, `library/`, `application/`, `scripts/`.
	Package,
}

/// The root a file belongs to (advanced brief §15.1).
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub enum Root {
	/// `library/`.
	Library,
	/// `application/`.
	Application,
	/// `scripts/`.
	Scripts,
	/// The folder of a package itself: its configuration files and the `.fa`
	/// files next to them.
	Package,
	/// Shared configuration helpers in the workspace folder.
	Workspace,
	/// The folder of a standalone file.
	Standalone,
}

impl Root {
	/// The folder name of a package root (`library`), if it is one.
	pub fn folder_name(self) -> Option<&'static str> {
		match self {
			Root::Library => Some("library"),
			Root::Application => Some("application"),
			Root::Scripts => Some("scripts"),
			Root::Workspace => Some("workspace"),
			Root::Package | Root::Standalone => None,
		}
	}
}

/// A configuration file.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub enum Configuration {
	/// `package.fa`
	Package,
	/// `workspace.fa`
	Workspace,
	/// `dependencies.fa`
	Dependencies,
}

/// What a file is.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub enum FileKind {
	/// A module: declarations and one export.
	Module,
	/// A `*.test.fa` file: declarations and tests, no export, never a name.
	Test,
	/// A `*.foreign.fa` file.
	Foreign,
	/// A `Text.html.fa` file: what the renderer `html` makes of the component `Text`.
	Implementation,
	/// A `Text.dom.js` file, or the `render.js` of its renderer: code for the platform.
	Platform,
	/// A program: the standalone file, or a script of `scripts/`. Top-level
	/// statements are allowed, the export is optional.
	Program,
	/// `package.fa`, `workspace.fa`, `dependencies.fa`.
	Configuration(Configuration),
}

/// A folder namespace (an index into [`Codebase::folders`]).
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, PartialOrd, Ord)]
pub struct FolderId(pub u32);

impl FileKind {
	/// Whether the file belongs to the modules of its package: it has one export.
	pub fn is_module(self) -> bool {
		matches!(self, Self::Module | Self::Foreign | Self::Implementation)
	}

	/// Whether the other files of its package, and those that depend on it, can need it.
	pub fn is_shared(self) -> bool {
		self.is_module() || self == Self::Platform
	}
}

impl FolderId {
	/// The index.
	pub fn index(self) -> usize {
		self.0 as usize
	}
}

/// An entry of a name table.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub enum Entry {
	/// A file (an index into [`Codebase::files`]): its export.
	File(usize),
	/// A folder: a namespace of its entries.
	Folder(FolderId),
}

/// A `.fa` file of the codebase.
#[derive(Clone, Debug, Hash)]
pub struct SourceFile {
	/// Index of the package that owns this path. Zero denotes the entry package.
	pub package: usize,
	/// The path relative to the codebase, with `/` separators (`library/(utils)/format.fa`).
	pub path: String,
	/// The module path: the path without `.fa` (`library/(utils)/format`).
	pub module: String,
	/// The name it is known by (`format`); for a test file, its name without `.test`.
	pub name: String,
	/// What it is.
	pub kind: FileKind,
	/// The folder whose table holds its siblings (groups are transparent).
	pub folder: FolderId,
	/// Its root.
	pub root: Root,
}

/// A folder namespace and its name table.
#[derive(Clone, Debug, Hash)]
pub struct Folder {
	/// Paths of separate packages can have the same spelling.
	pub package: usize,
	/// The path relative to the codebase, groups included (`library/reports`); `""` at the top.
	pub path: String,
	/// Its name (`reports`).
	pub name: String,
	/// Its entries by name, the contents of its `(group)` folders merged in.
	pub entries: BTreeMap<String, Entry>,
	/// Its test files (never names).
	pub tests: Vec<usize>,
	/// The files that implement a component for a renderer (never names), by their names without
	/// `.fa`, and the files for the platform, by their whole names.
	pub implementations: BTreeMap<String, usize>,
}

/// A problem found by the scan: `MOD001`, `MOD002` or `MOD003`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ScanDiagnostic {
	/// The code.
	pub code: &'static str,
	/// The message.
	pub message: String,
	/// The path of the entry (a file, or a folder).
	pub path: String,
	/// The file the diagnostic is shown on: the file itself, or for a folder
	/// the first file it contains.
	pub file: usize,
	/// For a collision, its logical namespace and the other file involved.
	pub conflict: Option<(FolderId, usize)>,
}

/// The files of a codebase and the name tables of its folders.
#[derive(Clone, Debug, Hash)]
pub struct Codebase {
	/// Its shape.
	pub layout: Layout,
	/// Its `.fa` files, sorted by path.
	pub files: Vec<SourceFile>,
	/// Its folders; the first one is the top folder (`""`).
	pub folders: Vec<Folder>,
	/// The problems of its names.
	pub diagnostics: Vec<ScanDiagnostic>,
	/// The name of each package, from that of the entry. A standalone program has none.
	names: Vec<String>,
	/// The folder of each root.
	roots: Vec<(Root, FolderId)>,
	/// Each package has its own `deps` namespace of library roots.
	dependencies: Vec<FolderId>,
	/// The files that the compiler holds: see [`Codebase::with_standard`].
	standard: Option<FolderId>,
	/// The names that every file sees, of those that the library declares.
	prelude: Option<FolderId>,
	/// The file of `std` that holds [`DERIVED`].
	derived: Option<usize>,
	relations: Option<usize>,
	/// The files of `std` that hold the settings of each package.
	settings: Vec<usize>,
	/// The renderer that the configuration of the application names.
	pub renderer: Option<String>,
}

/// Whether a name is a valid identifier: an ASCII letter or `_`, then ASCII
/// letters, digits or `_` (getting-started/syntax-basics).
pub fn is_identifier(name: &str) -> bool {
	let mut chars = name.chars();
	chars
		.next()
		.is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
		&& chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The file of `std` that holds the functions that the compiler writes. No program can name it.
pub const DERIVED: &str = "derived.fa";

/// The file of `std` that maintains the links of the relations. No program can name it.
const RELATIONS: &str = "relations.fa";

/// The file of `std` that holds the settings of a package. No program can name it.
pub fn settings_of(package: usize) -> String {
	format!("package{package}.fa")
}

/// Whether a folder name is a group: `(name)`.
fn is_group(name: &str) -> bool {
	name.len() >= 2 && name.starts_with('(') && name.ends_with(')')
}

/// The kind and name of a file from its file name (`format.fa`,
/// `math.test.fa`, `Database.foreign.fa`).
fn classify(file_name: &str) -> Option<(FileKind, &str)> {
	if is_platform_file(file_name) {
		return Some((FileKind::Platform, file_name));
	}
	let stem = file_name.strip_suffix(".fa")?;
	if let Some(name) = stem.strip_suffix(".test") {
		return Some((FileKind::Test, name));
	}
	if let Some(name) = stem.strip_suffix(".foreign") {
		return Some((FileKind::Foreign, name));
	}
	if is_implementation(stem) {
		return Some((FileKind::Implementation, stem));
	}
	Some((FileKind::Module, stem))
}

/// Whether a file with this name, without its extension, implements a component for a renderer.
fn is_implementation(stem: &str) -> bool {
	stem.split_once('.').is_some_and(|(component, renderer)| {
		is_identifier(component) && is_identifier(&renderer.replace('-', "_"))
	})
}

/// The file that makes a folder a renderer written in the language of its platform.
pub const PLATFORM_RENDERER: &str = "render.js";

/// Whether a JavaScript file has the name of a file that a renderer can need.
fn is_platform_file(file_name: &str) -> bool {
	let stem = file_name.strip_suffix(".js");
	file_name == PLATFORM_RENDERER || stem.is_some_and(is_implementation)
}

/// Whether a scan keeps a file with this name.
fn is_source(file_name: &str) -> bool {
	file_name.ends_with(".fa") || is_platform_file(file_name)
}

/// The configuration file a top-level file name is.
fn configuration(file_name: &str) -> Option<Configuration> {
	match file_name {
		"package.fa" => Some(Configuration::Package),
		"workspace.fa" => Some(Configuration::Workspace),
		"dependencies.fa" => Some(Configuration::Dependencies),
		_ => None,
	}
}

/// Folder names a scan never enters: outputs and tools' folders (hidden
/// folders are skipped too).
pub const SKIPPED_FOLDERS: &[&str] = &["build", "node_modules", "target"];

/// Whether a path relative to a package's folder is a file that
/// [`Codebase::scan_package`] reads: a `.fa` file at the root, or below
/// `library/`, `application/` or `scripts/` outside hidden and skipped
/// folders.
pub fn is_package_source(relative: &Path) -> bool {
	let parts: Vec<_> = relative
		.components()
		.map(|component| component.as_os_str().to_string_lossy())
		.collect();
	let Some((file, folders)) = parts.split_last() else {
		return false;
	};
	let root = folders.first().map(|first| first.as_ref());
	is_source(file)
		&& !file.starts_with('.')
		&& matches!(root, None | Some("library" | "application" | "scripts"))
		&& folders
			.iter()
			.all(|folder| !folder.starts_with('.') && !SKIPPED_FOLDERS.contains(&folder.as_ref()))
}

impl Codebase {
	/// Builds the codebase of `.fa` files given by their relative paths (`/`
	/// separators). In a package, only the configuration files and the files
	/// of `library/`, `application/` and `scripts/` count; `entry` (a
	/// standalone layout) names the program among them.
	pub fn from_paths<'p>(
		layout: Layout,
		paths: impl IntoIterator<Item = &'p str>,
		entry: Option<&str>,
	) -> Codebase {
		Self::build(
			layout,
			paths.into_iter().map(|path| (0, path)),
			entry,
			Vec::new(),
		)
	}

	/// Package zero is the selected program. Each other package contributes
	/// its own library and resolves names through its own dependencies.
	pub fn from_packages<'p>(
		paths: impl IntoIterator<Item = (usize, &'p str)>,
		dependencies: Vec<BTreeMap<String, usize>>,
	) -> Codebase {
		Self::build(Layout::Package, paths, None, dependencies)
	}

	fn build<'p>(
		layout: Layout,
		paths: impl IntoIterator<Item = (usize, &'p str)>,
		entry: Option<&str>,
		dependencies: Vec<BTreeMap<String, usize>>,
	) -> Codebase {
		let mut paths: Vec<_> = paths
			.into_iter()
			.filter(|(_, path)| is_source(path.rsplit('/').next().unwrap_or(path)))
			.collect();
		paths.sort_unstable();
		paths.dedup();
		leave_unrelated_scripts(&mut paths);
		let mut codebase = Codebase {
			layout,
			files: Vec::new(),
			dependencies: Vec::new(),
			standard: None,
			prelude: None,
			derived: None,
			relations: None,
			settings: Vec::new(),
			renderer: None,
			folders: vec![Folder {
				package: 0,
				path: String::new(),
				name: String::new(),
				entries: BTreeMap::new(),
				tests: Vec::new(),
				implementations: BTreeMap::new(),
			}],
			diagnostics: Vec::new(),
			names: Vec::new(),
			roots: Vec::new(),
		};
		if layout == Layout::Standalone {
			codebase.roots.push((Root::Standalone, FolderId(0)));
		}
		// Keep physical folders distinct. Groups contribute their entries to the parent.
		let mut folder_ids: BTreeMap<(usize, String), FolderId> = BTreeMap::new();
		// the entries added to each table, with the path that added them (collisions)
		let mut added: BTreeMap<(FolderId, String), Vec<(String, Entry)>> = BTreeMap::new();
		for (package, path) in paths {
			if package != 0 && (!path.starts_with("library/") || path.ends_with(".test.fa")) {
				continue;
			}
			let parts: Vec<&str> = path.split('/').collect();
			if parts
				.iter()
				.any(|part| part.is_empty() || part.starts_with('.'))
			{
				continue;
			}
			let (folders, file_name) = parts.split_at(parts.len() - 1);
			let file_name = file_name[0];
			let root = match layout {
				Layout::Standalone => Root::Standalone,
				Layout::Package => match folders.first() {
					None => Root::Package,
					Some(&"library") => Root::Library,
					Some(&"application") => Root::Application,
					Some(&"scripts") => Root::Scripts,
					Some(&"workspace") => Root::Workspace,
					Some(_) => continue,
				},
			};
			let Some((mut kind, name)) = classify(file_name) else {
				continue;
			};
			if root == Root::Package
				&& let Some(configuration) = configuration(file_name)
			{
				kind = FileKind::Configuration(configuration);
			}
			let is_program = match layout {
				Layout::Standalone => entry == Some(path),
				Layout::Package => root == Root::Scripts,
			};
			// a standalone foreign file runs too (its module stays `name.foreign`)
			if is_program && matches!(kind, FileKind::Module | FileKind::Foreign) {
				kind = FileKind::Program;
			}
			// the folders on the way: a package root is a root, not an entry of the top folder
			let mut folder = FolderId(0);
			let mut shown = String::new();
			for (depth, &part) in folders.iter().enumerate() {
				if !shown.is_empty() {
					shown.push('/');
				}
				shown.push_str(part);
				if is_group(part) {
					continue;
				}
				let key = (package, shown.clone());
				let next = match folder_ids.get(&key) {
					Some(&next) => next,
					None => {
						let next = FolderId(codebase.folders.len() as u32);
						codebase.folders.push(Folder {
							package,
							path: shown.clone(),
							name: part.to_string(),
							entries: BTreeMap::new(),
							tests: Vec::new(),
							implementations: BTreeMap::new(),
						});
						folder_ids.insert(key, next);
						let is_root = layout == Layout::Package && depth == 0;
						if is_root {
							codebase.roots.push((root, next));
						} else {
							added
								.entry((folder, part.to_string()))
								.or_default()
								.push((shown.clone(), Entry::Folder(next)));
						}
						next
					}
				};
				folder = next;
			}
			let index = codebase.files.len();
			codebase.files.push(SourceFile {
				package,
				path: path.to_string(),
				module: path.strip_suffix(".fa").unwrap_or(path).to_string(),
				name: name.to_string(),
				kind,
				folder,
				root,
			});
			match kind {
				FileKind::Test => codebase.folders[folder.index()].tests.push(index),
				FileKind::Implementation | FileKind::Platform => {
					let implementations = &mut codebase.folders[folder.index()].implementations;
					implementations.insert(name.to_string(), index);
				}
				FileKind::Configuration(_) => {}
				_ => added
					.entry((folder, name.to_string()))
					.or_default()
					.push((path.to_string(), Entry::File(index))),
			}
		}
		codebase.roots.sort_by_key(|&(root, _)| root as u8);
		codebase.fill_tables(added);
		codebase.check_implementations();
		if layout == Layout::Package {
			codebase.add_dependencies(dependencies);
		}
		codebase
	}

	/// Names the packages. The library of one can be a renderer.
	pub fn with_names(mut self, names: &[String]) -> Codebase {
		self.names = names.to_vec();
		for &(root, folder) in &self.roots {
			let folder = &mut self.folders[folder.index()];
			if root == Root::Library {
				folder.name.clone_from(&names[folder.package]);
			}
		}
		self
	}

	/// A file like `Text.html.fa` is beside the component that it implements, or with the renderer.
	fn check_implementations(&mut self) {
		for folder in &self.folders {
			if let Some(&file) = folder.implementations.get(PLATFORM_RENDERER)
				&& let Some(&Entry::File(_)) = folder.entries.get("render")
			{
				self.diagnostics.push(ScanDiagnostic {
					code: "MOD003",
					message: "A renderer is written in Fa or in JavaScript: keep `render.fa` or `render.js`".into(),
					path: self.files[file].path.clone(),
					file,
					conflict: None,
				});
			}
			for (name, &file) in &folder.implementations {
				let component = name.split('.').next().unwrap_or_default();
				if self.files[file].kind == FileKind::Implementation
					&& !folder.entries.contains_key(component)
					&& !folder.entries.contains_key("render")
				{
					let message = format!(
						"`{name}.fa` implements the component `{component}` for a renderer: put it beside `{component}.fa`, or in the folder of the renderer"
					);
					self.diagnostics.push(ScanDiagnostic {
						code: "MOD001",
						message,
						path: self.files[file].path.clone(),
						file,
						conflict: None,
					});
				}
			}
		}
	}

	/// Adds the files of the namespace `std`, a package of its own after the others.
	pub fn with_standard<'p>(mut self, paths: impl IntoIterator<Item = &'p str>) -> Codebase {
		let library = Self::from_paths(Layout::Standalone, paths, None);
		let package = self.dependencies.len().max(1);
		let (files, folders) = (self.files.len(), self.folders.len() as u32);
		let moved = |folder: FolderId| FolderId(folder.0 + folders);
		self.files
			.extend(library.files.into_iter().map(|file| SourceFile {
				package,
				folder: moved(file.folder),
				..file
			}));
		self.folders
			.extend(library.folders.into_iter().map(|mut folder| {
				folder.package = package;
				for file in folder.implementations.values_mut() {
					*file += files;
				}
				for entry in folder.entries.values_mut() {
					*entry = match *entry {
						Entry::File(file) => Entry::File(file + files),
						Entry::Folder(inner) => Entry::Folder(moved(inner)),
					};
				}
				folder
			}));
		self.roots.push((Root::Standalone, FolderId(folders)));
		self.standard = Some(FolderId(folders));
		let entries = &mut self.folders[folders as usize].entries;
		if let Some(Entry::Folder(prelude)) = entries.remove("prelude") {
			self.prelude = Some(prelude);
		}
		let mut hidden = |path: &str| match entries.remove(path.trim_end_matches(".fa"))? {
			Entry::File(file) => Some(file),
			Entry::Folder(_) => None,
		};
		self.derived = hidden(DERIVED);
		self.relations = hidden(RELATIONS);
		self.settings = (0..)
			.map_while(|package| hidden(&settings_of(package)))
			.collect();
		self
	}

	/// A name of the prelude that the library declares.
	pub fn prelude(&self, name: &str) -> Option<Entry> {
		self.member(self.prelude?, name)
	}

	/// The file that maintains the links of the relations.
	pub fn relations(&self) -> Option<usize> {
		self.relations
	}

	/// The file of the functions that the compiler writes.
	pub fn derived(&self) -> Option<usize> {
		self.derived
	}

	/// The file that holds the functions of the platform for this one: `now.platform.js` for `now.fa`.
	pub fn platform(&self, file: usize) -> Option<usize> {
		let file = &self.files[file];
		let folder = &self.folders[file.folder.index()];
		let name = format!("{}.platform.js", file.name);
		folder.implementations.get(&name).copied()
	}

	/// The file `std.package` for the code of this one.
	pub fn settings(&self, file: usize) -> Option<usize> {
		(self.settings.get(self.files[file].package)).copied()
	}

	/// The folder of the files that the compiler holds.
	pub fn standard(&self) -> Option<FolderId> {
		self.standard
	}

	/// The folder of a renderer and the file that makes it one, given its name in the standard library,
	/// its key among the dependencies of the application, or its folder in the library of the program.
	pub fn renderer_named(&self, name: &str) -> Option<(FolderId, usize)> {
		let library = self.root_folder(Root::Library);
		let known = [self.standard, self.dependencies.first().copied(), library];
		known.into_iter().flatten().find_map(|namespace| {
			let Entry::Folder(id) = self.member(namespace, name)? else {
				return None;
			};
			let folder = &self.folders[id.index()];
			let file = match folder.entries.get("render") {
				Some(&Entry::File(file)) => file,
				_ => *folder.implementations.get(PLATFORM_RENDERER)?,
			};
			Some((id, file))
		})
	}

	/// The package of a file and its path there. It is the same for every entry and wherever the
	/// workspace is.
	pub fn origin(&self, file: usize) -> String {
		let SourceFile { package, path, .. } = &self.files[file];
		let package = match self.names.get(*package) {
			Some(name) => name,
			None if self.is_standard(file) => "std",
			None => "",
		};
		format!("{package}/{path}")
	}

	/// Whether the compiler holds this file.
	pub fn is_standard(&self, file: usize) -> bool {
		self.standard.is_some_and(|standard| {
			self.files[file].package == self.folders[standard.index()].package
		})
	}

	/// A dependency alias points at the original library table. Paths through
	/// different aliases therefore select the same file and the same export.
	fn add_dependencies(&mut self, mut packages: Vec<BTreeMap<String, usize>>) {
		if packages.is_empty() {
			packages.push(BTreeMap::new());
		}
		let mut libraries: BTreeMap<_, _> = self
			.roots
			.iter()
			.filter(|(root, _)| *root == Root::Library)
			.map(|&(_, id)| (self.folders[id.index()].package, id))
			.collect();
		for (package, aliases) in packages.into_iter().enumerate() {
			let deps = self.namespace(package, "deps");
			self.dependencies.push(deps);
			for (name, target) in aliases {
				// A declared key still exists when the library exports nothing.
				// The package's configuration helpers must stay private.
				let library = libraries
					.entry(target)
					.or_insert_with(|| self.namespace(target, "library"));
				self.folders[deps.index()]
					.entries
					.insert(name, Entry::Folder(*library));
			}
		}
	}

	fn namespace(&mut self, package: usize, name: &str) -> FolderId {
		let id = FolderId(self.folders.len() as u32);
		self.folders.push(Folder {
			package,
			name: name.into(),
			path: name.into(),
			entries: BTreeMap::new(),
			tests: Vec::new(),
			implementations: BTreeMap::new(),
		});
		id
	}

	/// Fills the name tables, reporting invalid names and collisions.
	fn fill_tables(&mut self, added: BTreeMap<(FolderId, String), Vec<(String, Entry)>>) {
		let mut by_folder: BTreeMap<FolderId, Vec<(String, String, Entry)>> = BTreeMap::new();
		for ((folder, name), entries) in added {
			for (path, entry) in entries {
				by_folder
					.entry(folder)
					.or_default()
					.push((name.clone(), path, entry));
			}
		}
		for (folder, entries) in by_folder {
			// lowercased name → the first name with that spelling
			let mut spellings: BTreeMap<String, (String, String, Entry)> = BTreeMap::new();
			for (name, path, entry) in entries {
				if !is_identifier(&name) {
					let what = match entry {
						Entry::File(_) => "file",
						Entry::Folder(_) => "folder",
					};
					let shown = path.rsplit('/').next().unwrap_or(&path).to_string();
					self.diagnostics.push(ScanDiagnostic {
						code: "MOD001",
						message: format!(
							"`{shown}` is not a valid name: the name of a {what} is an identifier (letters, digits and `_`, not starting with a digit), ex: `{}`",
							suggest_identifier(&name)
						),
						path,
						file: self.first_file(entry),
						conflict: None,
					});
					continue;
				}
				let table = &mut self.folders[folder.index()].entries;
				if let Some(&previous) = table.get(&name) {
					let file = self.first_file(entry);
					let previous_path = self.entry_path(previous);
					let previous_file = self.first_file(previous);
					for (on, other, at, related) in [
						(path.clone(), previous_path.clone(), file, previous_file),
						(previous_path.clone(), path.clone(), previous_file, file),
					] {
						self.diagnostics.push(ScanDiagnostic {
							code: "MOD003",
							message: format!(
								"`{name}` names both `{on}` and `{other}`: rename one of them"
							),
							path: on,
							file: at,
							conflict: Some((folder, related)),
						});
					}
					continue;
				}
				let lower = name.to_ascii_lowercase();
				if let Some((other, other_path, other_entry)) = spellings.get(&lower) {
					let file = self.first_file(entry);
					let other_file = self.first_file(*other_entry);
					for (on, at, related, this, that) in [
						(path.clone(), file, other_file, name.clone(), other.clone()),
						(
							other_path.clone(),
							other_file,
							file,
							other.clone(),
							name.clone(),
						),
					] {
						self.diagnostics.push(ScanDiagnostic {
							code: "MOD002",
							message: format!(
								"`{this}` and `{that}` differ only by case: some file systems can't tell them apart, rename one of them"
							),
							path: on,
							file: at,
							conflict: Some((folder, related)),
						});
					}
				} else {
					spellings.insert(lower, (name.clone(), path.clone(), entry));
				}
				self.folders[folder.index()].entries.insert(name, entry);
			}
		}
		self.diagnostics
			.sort_by(|a, b| (a.file, &a.path, a.code).cmp(&(b.file, &b.path, b.code)));
		self.diagnostics.dedup();
	}

	/// The path of an entry.
	fn entry_path(&self, entry: Entry) -> String {
		match entry {
			Entry::File(file) => self.files[file].path.clone(),
			Entry::Folder(folder) => self.folders[folder.index()].path.clone(),
		}
	}

	/// The file an entry's diagnostics are shown on: the file, or the first
	/// file of a folder (by path).
	fn first_file(&self, entry: Entry) -> usize {
		match entry {
			Entry::File(file) => file,
			Entry::Folder(folder) => {
				let prefix = format!("{}/", self.folders[folder.index()].path);
				self.files
					.iter()
					.position(|file| {
						file.package == self.folders[folder.index()].package
							&& file.path.starts_with(&prefix)
					})
					.unwrap_or(0)
			}
		}
	}

	/// Scans a package folder: its top-level `.fa` files (configuration) and
	/// the `.fa` files of `library/`, `application/` and `scripts/`.
	pub fn scan_package(directory: &Path) -> io::Result<Codebase> {
		let mut paths = Vec::new();
		for entry in fs::read_dir(directory)? {
			let entry = entry?;
			let name = entry.file_name().to_string_lossy().to_string();
			if name.starts_with('.') {
				continue;
			}
			let kind = entry.file_type()?;
			if kind.is_file() && is_source(&name) {
				paths.push(name);
			} else if kind.is_dir()
				&& matches!(name.as_str(), "library" | "application" | "scripts")
			{
				collect_fa_files(&entry.path(), &name, &mut paths)?;
			}
		}
		Ok(Codebase::from_paths(
			Layout::Package,
			paths.iter().map(String::as_str),
			None,
		))
	}

	/// Scans the library of a package used as a dependency: only the `.fa`
	/// files of its `library/` (its application, scripts and configuration
	/// are not what it exports).
	pub fn scan_library(directory: &Path) -> io::Result<Codebase> {
		let mut paths = Vec::new();
		let library = directory.join("library");
		if library.is_dir() {
			collect_fa_files(&library, "library", &mut paths)?;
		}
		Ok(Codebase::from_paths(
			Layout::Package,
			paths.iter().map(String::as_str),
			None,
		))
	}

	/// Index names relative to the entry directory. Source text is read only
	/// by the driver, once a path resolves to a file.
	pub fn scan_standalone(file: &Path) -> io::Result<(Codebase, usize)> {
		let directory = match file.parent() {
			Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
			_ => PathBuf::from("."),
		};
		let file_name = file
			.file_name()
			.map(|name| name.to_string_lossy().to_string())
			.unwrap_or_default();
		let mut paths = Vec::new();
		collect_fa_files(&directory, "", &mut paths)?;
		if !paths.contains(&file_name) {
			paths.push(file_name.clone());
		}
		let codebase = Codebase::from_paths(
			Layout::Standalone,
			paths.iter().map(String::as_str),
			Some(&file_name),
		);
		let index = codebase
			.file_by_path(&file_name)
			.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "the file is not a .fa file"))?;
		Ok((codebase, index))
	}

	/// The index of the file with this relative path.
	pub fn file_by_path(&self, path: &str) -> Option<usize> {
		self.files.iter().position(|file| file.path == path)
	}

	/// The index of the file of a module path (`library/math`).
	pub fn file_by_module(&self, module: &str) -> Option<usize> {
		self.files.iter().position(|file| file.module == module)
	}

	/// The folder of a root, if the codebase has it.
	pub fn root_folder(&self, root: Root) -> Option<FolderId> {
		self.package_root(0, root)
	}

	fn package_root(&self, package: usize, root: Root) -> Option<FolderId> {
		self.roots
			.iter()
			.find(|&&(other, folder)| {
				other == root && self.folders[folder.index()].package == package
			})
			.map(|&(_, folder)| folder)
	}

	/// The roots of the codebase.
	pub fn roots(&self) -> impl Iterator<Item = (Root, FolderId)> + '_ {
		self.roots
			.iter()
			.copied()
			.filter(|(_, folder)| self.folders[folder.index()].package == 0)
	}

	/// Select the first component of an explicit module path. Lexical names,
	/// the file's own export and the standard library belong to the checker.
	pub fn lookup(&self, from: usize, name: &str) -> Option<Entry> {
		let file = self.files.get(from)?;
		let folder = match (name, file.root) {
			("folder", _) => file.folder,
			("workspace", Root::Package) => self.root_folder(Root::Workspace)?,
			(_, Root::Package | Root::Workspace) => return None,
			("root", root) => self.package_root(file.package, root)?,
			("library", Root::Application | Root::Scripts) => {
				self.package_root(file.package, Root::Library)?
			}
			("deps", Root::Library | Root::Application | Root::Scripts) => {
				*self.dependencies.get(file.package)?
			}
			_ => return None,
		};
		Some(Entry::Folder(folder))
	}

	/// The entry named `name` of a folder namespace.
	pub fn member(&self, folder: FolderId, name: &str) -> Option<Entry> {
		self.folders.get(folder.index())?.entries.get(name).copied()
	}

	/// Namespace roots available for completions in this file.
	pub fn visible_names(&self, from: usize) -> Vec<String> {
		["deps", "folder", "library", "root", "workspace"]
			.into_iter()
			.filter(|name| self.lookup(from, name).is_some())
			.map(str::to_owned)
			.collect()
	}

	/// Suggest a path for a missing bare name without requesting its source.
	pub fn suggested_path(&self, from: usize, name: &str) -> Option<String> {
		for prefix in ["folder", "root", "deps", "library", "workspace"] {
			if let Some(Entry::Folder(folder)) = self.lookup(from, prefix)
				&& let Some(entry) = self.member(folder, name)
				&& entry != Entry::File(from)
			{
				return Some(format!("{prefix}.{name}"));
			}
		}
		None
	}

	/// The test files of the codebase.
	pub fn test_files(&self) -> impl Iterator<Item = usize> + '_ {
		(0..self.files.len()).filter(|&file| self.files[file].kind == FileKind::Test)
	}

	/// Whether a test file named like `name` sits in the folder of a file:
	/// "test files can't be used from other files".
	pub fn is_test_name(&self, from: usize, name: &str) -> bool {
		let Some(file) = self.files.get(from) else {
			return false;
		};
		self.folders[file.folder.index()].tests.iter().any(|&test| {
			self.files[test].name == name || format!("{}.test", self.files[test].name) == name
		})
	}
}

/// An identifier close to an invalid name (`my-file` → `myFile`).
fn suggest_identifier(name: &str) -> String {
	let mut out = String::new();
	let mut upper = false;
	for c in name.chars() {
		if c.is_ascii_alphanumeric() || c == '_' {
			if upper {
				out.push(c.to_ascii_uppercase());
			} else {
				out.push(c);
			}
			upper = false;
		} else {
			upper = !out.is_empty();
		}
	}
	if out.chars().next().is_none_or(|c| c.is_ascii_digit()) {
		out.insert(0, '_');
	}
	out
}

/// Leaves the JavaScript files of the folders that hold neither Fa files nor a renderer, as those of
/// another tool. Such a folder is not a namespace.
fn leave_unrelated_scripts(paths: &mut Vec<(usize, &str)>) {
	let folder = |path: &str| path.rfind('/').unwrap_or(0);
	let is_script = |path: &str| path.ends_with(".js");
	let known = paths
		.iter()
		.filter(|(_, path)| !is_script(path) || path.rsplit('/').next() == Some(PLATFORM_RENDERER));
	let known: BTreeSet<_> = known
		.map(|&(package, path)| (package, &path[..folder(path)]))
		.collect();
	paths.retain(|&(package, path)| {
		!is_script(path) || known.contains(&(package, &path[..folder(path)]))
	});
}

/// Collects the relative paths of the source files under a folder (skipping
/// names that start with `.` and the output folders).
fn collect_fa_files(directory: &Path, prefix: &str, out: &mut Vec<String>) -> io::Result<()> {
	// The builder sorts all paths once, including entries from other roots.
	for entry in fs::read_dir(directory)?.filter_map(Result::ok) {
		let name = entry.file_name().to_string_lossy().to_string();
		if name.starts_with('.') {
			continue;
		}
		let relative = if prefix.is_empty() {
			name.clone()
		} else {
			format!("{prefix}/{name}")
		};
		let Ok(kind) = entry.file_type() else {
			continue;
		};
		if kind.is_dir() {
			if !SKIPPED_FOLDERS.contains(&name.as_str()) {
				// an unreadable folder is skipped, like a folder without `.fa` files
				let _ = collect_fa_files(&entry.path(), &relative, out);
			}
		} else if kind.is_file() && is_source(&name) {
			out.push(relative);
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn package(paths: &[&str]) -> Codebase {
		Codebase::from_paths(Layout::Package, paths.iter().copied(), None)
	}

	#[test]
	fn package_sources_are_the_files_a_package_scan_reads() {
		for path in [
			"package.fa",
			"helpers.fa",
			"library/math.fa",
			"application/main.fa",
			"scripts/seed/data.fa",
			"library/math.test.fa",
		] {
			assert!(is_package_source(Path::new(path)), "{path}");
		}
		for path in [
			"notes/draft.fa",
			"build/bun/main.fa",
			"library/build/x.fa",
			"library/.hidden/x.fa",
			".x.fa",
			"library/readme.md",
			"",
		] {
			assert!(!is_package_source(Path::new(path)), "{path}");
		}
	}

	fn codes(codebase: &Codebase) -> Vec<(&'static str, String)> {
		codebase
			.diagnostics
			.iter()
			.map(|d| (d.code, d.path.clone()))
			.collect()
	}

	fn path(codebase: &Codebase, from: usize, path: &str) -> Option<Entry> {
		let mut parts = path.split('.');
		let mut entry = codebase.lookup(from, parts.next()?)?;
		for part in parts {
			let Entry::Folder(folder) = entry else {
				return None;
			};
			entry = codebase.member(folder, part)?;
		}
		Some(entry)
	}

	#[test]
	fn dependency_lookup_uses_the_package_of_the_mentioning_file() {
		let codebase = Codebase::from_packages(
			[
				(0, "application/main.fa"),
				(0, "library/local.fa"),
				(1, "library/local.fa"),
				(1, "library/nested/inner.fa"),
				(2, "library/(utils)/local.fa"),
			],
			vec![
				BTreeMap::from([("shared".into(), 1)]),
				BTreeMap::from([("helpers".into(), 2)]),
				BTreeMap::new(),
			],
		);
		assert!(codebase.diagnostics.is_empty());
		assert_eq!(
			path(&codebase, 0, "deps.shared.local"),
			Some(Entry::File(2))
		);
		assert_eq!(path(&codebase, 3, "root.local"), Some(Entry::File(2)));
		assert_eq!(
			path(&codebase, 3, "deps.helpers.local"),
			Some(Entry::File(4))
		);
		assert_eq!(path(&codebase, 3, "folder.local"), None);
		assert_eq!(path(&codebase, 3, "library"), None);
		assert_eq!(path(&codebase, 0, "deps.helpers"), None);
		assert_eq!(path(&codebase, 3, "deps.shared"), None);
		assert_eq!(path(&codebase, 0, "shared"), None);
		assert_eq!(path(&codebase, 0, "local"), None);
		assert_eq!(
			codebase.visible_names(0),
			["deps", "folder", "library", "root"]
		);
	}

	#[test]
	fn the_standard_files_are_a_package_after_the_others() {
		let codebase = Codebase::from_packages(
			[(0, "application/main.fa"), (1, "library/local.fa")],
			vec![BTreeMap::from([("shared".into(), 1)]), BTreeMap::new()],
		)
		.with_standard(["html/escape.fa"]);
		let library = codebase.standard().expect("the standard files");
		let Some(Entry::Folder(html)) = codebase.member(library, "html") else {
			panic!("missing folder");
		};
		assert_eq!(codebase.member(html, "escape"), Some(Entry::File(2)));
		assert_eq!(codebase.files[2].package, 2);
		assert!(codebase.is_standard(2));
		assert!(!codebase.is_standard(1));
		assert_eq!(path(&codebase, 0, "html"), None);
		assert_eq!(path(&codebase, 2, "root.html.escape"), Some(Entry::File(2)));
		assert_eq!(
			path(&codebase, 0, "deps.shared.local"),
			Some(Entry::File(1))
		);
	}

	#[test]
	fn an_empty_dependency_keeps_its_key_and_exposes_no_helpers() {
		let codebase = Codebase::from_packages(
			[
				(0, "application/main.fa"),
				(0, "helper.fa"),
				(1, "other.fa"),
			],
			vec![BTreeMap::from([("empty".into(), 1)]), BTreeMap::new()],
		);
		let Some(Entry::Folder(empty)) = path(&codebase, 0, "deps.empty") else {
			panic!("missing dependency key");
		};
		assert!(codebase.folders[empty.index()].entries.is_empty());
		assert_eq!(path(&codebase, 0, "library"), None);
	}

	#[test]
	fn namespaces_depend_on_the_source_tree() {
		let codebase = package(&[
			"package.fa",
			"settings.fa",
			"workspace/tools.fa",
			"library/math.fa",
			"scripts/nested/run.fa",
			"application/main.fa",
			"application/library/sub.fa",
		]);
		assert!(
			codebase.diagnostics.is_empty(),
			"{:?}",
			codebase.diagnostics
		);
		let file = |path| codebase.file_by_path(path).unwrap();
		let config = file("package.fa");
		assert_eq!(codebase.visible_names(config), ["folder", "workspace"]);
		assert_eq!(
			path(&codebase, config, "folder.settings"),
			Some(Entry::File(file("settings.fa")))
		);
		assert_eq!(
			path(&codebase, config, "workspace.tools"),
			Some(Entry::File(file("workspace/tools.fa")))
		);
		assert_eq!(path(&codebase, config, "folder.package"), None);
		assert_eq!(path(&codebase, config, "folder.library"), None);
		assert_eq!(
			codebase.visible_names(file("workspace/tools.fa")),
			["folder"]
		);
		assert_eq!(
			codebase.visible_names(file("library/math.fa")),
			["deps", "folder", "root"]
		);
		let main = file("application/main.fa");
		assert_eq!(
			path(&codebase, main, "root.library.sub"),
			Some(Entry::File(file("application/library/sub.fa")))
		);
		for from in [main, file("scripts/nested/run.fa")] {
			assert_eq!(
				path(&codebase, from, "library.math"),
				Some(Entry::File(file("library/math.fa")))
			);
			assert_eq!(path(&codebase, from, "root.math"), None);
			assert_eq!(path(&codebase, from, "workspace"), None);
		}
	}

	#[test]
	fn groups_merge_into_their_parent_without_crossing_namespaces() {
		let codebase = package(&[
			"library/(utils)/format.fa",
			"library/reports/(charts)/bar.fa",
			"library/reports/summary.fa",
			"library/reports/format.fa",
		]);
		assert!(
			codebase.diagnostics.is_empty(),
			"{:?}",
			codebase.diagnostics
		);
		let file = |name| codebase.file_by_path(name).unwrap();
		let summary = file("library/reports/summary.fa");
		let bar = file("library/reports/(charts)/bar.fa");
		assert_eq!(
			path(&codebase, summary, "folder.bar"),
			Some(Entry::File(bar))
		);
		assert_eq!(
			path(&codebase, bar, "folder.summary"),
			Some(Entry::File(summary))
		);
		assert_eq!(
			path(&codebase, bar, "root.reports.summary"),
			Some(Entry::File(summary))
		);
		assert_eq!(path(&codebase, bar, "format"), None);
		assert_eq!(path(&codebase, bar, "root.summary"), None);
		assert_eq!(
			path(&codebase, bar, "folder.format"),
			Some(Entry::File(file("library/reports/format.fa")))
		);
		assert_eq!(
			path(&codebase, bar, "root.format"),
			Some(Entry::File(file("library/(utils)/format.fa")))
		);
	}

	#[test]
	fn collisions_and_invalid_names() {
		let folders = package(&["library/(a)/report/x.fa", "library/(b)/report/y.fa"]);
		assert_eq!(
			codes(&folders),
			[
				("MOD003", "library/(a)/report".into()),
				("MOD003", "library/(b)/report".into()),
			]
		);
		let codebase = package(&["library/report.fa", "library/report/x.fa"]);
		let found = codes(&codebase);
		assert_eq!(found.len(), 2, "{found:?}");
		assert!(found.iter().all(|(code, _)| *code == "MOD003"));
		let x = codebase.file_by_path("library/report/x.fa").unwrap();
		assert!(codebase.diagnostics.iter().any(|d| d.file == x));

		let codebase = package(&["library/User.fa", "library/user.fa"]);
		assert_eq!(
			codes(&codebase)
				.iter()
				.map(|(code, _)| *code)
				.collect::<Vec<_>>(),
			["MOD002", "MOD002"]
		);

		let codebase = package(&["library/my-file.fa", "library/2d/x.fa"]);
		let found = codes(&codebase);
		assert_eq!(found.len(), 2, "{found:?}");
		assert!(found.iter().all(|(code, _)| *code == "MOD001"));
		assert!(
			codebase.diagnostics[0].message.contains("myFile")
				|| codebase.diagnostics[1].message.contains("myFile")
		);

		let codebase = package(&["library/(a)/format.fa", "library/format.fa"]);
		assert_eq!(codes(&codebase).len(), 2);
	}

	#[test]
	fn test_kinds_of_files() {
		let codebase = package(&[
			"library/math.fa",
			"library/math.test.fa",
			"library/Database.foreign.fa",
			"scripts/seed.fa",
		]);
		assert!(
			codebase.diagnostics.is_empty(),
			"{:?}",
			codebase.diagnostics
		);
		let math = codebase.file_by_module("library/math").unwrap();
		let test = codebase.file_by_module("library/math.test").unwrap();
		assert_eq!(codebase.files[test].kind, FileKind::Test);
		assert_eq!(
			path(&codebase, test, "folder.math"),
			Some(Entry::File(math))
		);
		assert!(codebase.is_test_name(math, "math"));
		let foreign = codebase.file_by_module("library/Database.foreign").unwrap();
		assert_eq!(
			path(&codebase, math, "folder.Database"),
			Some(Entry::File(foreign))
		);
		assert_eq!(codebase.files[foreign].kind, FileKind::Foreign);
		let seed = codebase.file_by_module("scripts/seed").unwrap();
		assert_eq!(codebase.files[seed].kind, FileKind::Program);
		let library = codebase.root_folder(Root::Library).unwrap();
		assert_eq!(
			codebase.lookup(seed, "library"),
			Some(Entry::Folder(library))
		);
		assert_eq!(codebase.test_files().collect::<Vec<_>>(), [test]);
	}

	#[test]
	fn the_files_of_a_renderer_are_not_names() {
		let codebase = package(&[
			"library/views/Chart.fa",
			"library/views/Chart.html.fa",
			"library/views/Chart.pdf-lines.fa",
			"library/views/Graph.html.fa",
			"library/lines/render.fa",
			"library/lines/Text.lines.fa",
		]);
		let chart = codebase.file_by_module("library/views/Chart").unwrap();
		let html = codebase.file_by_module("library/views/Chart.html").unwrap();
		assert_eq!(codebase.files[html].kind, FileKind::Implementation);
		let folder = &codebase.folders[codebase.files[chart].folder.index()];
		assert_eq!(folder.entries.len(), 1);
		assert_eq!(folder.implementations.get("Chart.html"), Some(&html));
		assert!(folder.implementations.contains_key("Chart.pdf-lines"));
		let stray = "library/views/Graph.html.fa".to_owned();
		assert_eq!(codes(&codebase), [("MOD001", stray)]);
		let codebase = package(&["library/lines/render.fa", "library/lines/render.js"]);
		let second = "library/lines/render.js".to_owned();
		assert_eq!(codes(&codebase), [("MOD003", second)]);
	}

	#[test]
	fn a_scan_keeps_the_javascript_files_of_the_renderers() {
		let codebase = package(&[
			"library/views/Chart.fa",
			"library/views/Chart.dom.js",
			"library/views/helper.js",
			"library/views/jquery.min.js",
			"library/canvas/render.js",
			"library/canvas/Text.canvas.js",
			"library/vendor/jquery.min.js",
		]);
		assert_eq!(codes(&codebase), []);
		let chart = codebase.file_by_path("library/views/Chart.dom.js").unwrap();
		assert_eq!(codebase.files[chart].kind, FileKind::Platform);
		let folder = &codebase.folders[codebase.files[chart].folder.index()];
		assert_eq!(folder.implementations.get("Chart.dom.js"), Some(&chart));
		assert!(
			codebase
				.file_by_path("library/canvas/Text.canvas.js")
				.is_some()
		);
		for path in ["library/views/helper.js", "library/vendor/jquery.min.js"] {
			assert_eq!(codebase.file_by_path(path), None);
		}
		let library = &codebase.folders[codebase.root_folder(Root::Library).unwrap().index()];
		assert!(library.entries.contains_key("canvas"));
		assert!(!library.entries.contains_key("vendor"));
	}

	#[test]
	fn a_standalone_file_sees_its_folder() {
		let codebase = Codebase::from_paths(
			Layout::Standalone,
			[
				"hello.fa",
				"mySiblingFile.fa",
				"utils/format.fa",
				".hidden/x.fa",
			],
			Some("hello.fa"),
		);
		let hello = codebase.file_by_path("hello.fa").unwrap();
		assert_eq!(codebase.files[hello].kind, FileKind::Program);
		let sibling = codebase.file_by_path("mySiblingFile.fa").unwrap();
		assert_eq!(codebase.files[sibling].kind, FileKind::Module);
		assert_eq!(
			path(&codebase, hello, "folder.mySiblingFile"),
			Some(Entry::File(sibling))
		);
		let Some(Entry::Folder(utils)) = path(&codebase, hello, "root.utils") else {
			panic!("utils is a folder");
		};
		let format = codebase.file_by_path("utils/format.fa").unwrap();
		assert_eq!(codebase.member(utils, "format"), Some(Entry::File(format)));
		assert_eq!(
			path(&codebase, format, "root.mySiblingFile"),
			Some(Entry::File(sibling)),
			"root entries"
		);
		assert_eq!(codebase.visible_names(hello), ["folder", "root"]);
		assert_eq!(
			codebase.lookup(hello, "root"),
			codebase.lookup(hello, "folder")
		);
		assert_eq!(path(&codebase, format, "folder.mySiblingFile"), None);
		assert_eq!(codebase.files.len(), 3, "dot folders are skipped");
	}

	#[test]
	fn scans_the_disk() {
		let directory = tempfile::TempDir::new().unwrap();
		let root = directory.path();
		for path in [
			"package.fa",
			"library/math.fa",
			"library/math.test.fa",
			"application/main.fa",
			"build/bun/main.js",
			"notes/x.fa",
		] {
			let path = root.join(path);
			fs::create_dir_all(path.parent().unwrap()).unwrap();
			fs::write(path, "").unwrap();
		}
		let codebase = Codebase::scan_package(root).unwrap();
		let paths: Vec<&str> = codebase.files.iter().map(|f| f.path.as_str()).collect();
		assert_eq!(
			paths,
			[
				"application/main.fa",
				"library/math.fa",
				"library/math.test.fa",
				"package.fa"
			]
		);
		let (standalone, index) = Codebase::scan_standalone(&root.join("library/math.fa")).unwrap();
		assert_eq!(standalone.files[index].path, "math.fa");
		assert_eq!(standalone.files[index].kind, FileKind::Program);
	}

	#[test]
	fn standalone_discovery_indexes_paths_without_reading_sources() {
		let directory = tempfile::TempDir::new().unwrap();
		let root = directory.path();
		for path in [
			"main.fa",
			"(helpers)/item.fa",
			"shapes/circle.fa",
			"build/ignored.fa",
			".hidden/ignored.fa",
			"target/ignored.fa",
			"node_modules/ignored.fa",
		] {
			let path = root.join(path);
			fs::create_dir_all(path.parent().unwrap()).unwrap();
			fs::write(path, [0xff]).unwrap();
		}
		let (codebase, entry) = Codebase::scan_standalone(&root.join("main.fa")).unwrap();
		assert_eq!(codebase.files.len(), 3);
		assert_eq!(codebase.files[entry].path, "main.fa");
		assert_eq!(path(&codebase, entry, "folder.item"), Some(Entry::File(0)));
		assert_eq!(
			path(&codebase, entry, "root.shapes.circle"),
			Some(Entry::File(2))
		);
	}
}
