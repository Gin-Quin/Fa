//! Local dependencies are aliases for workspace libraries. Each package
//! has its own aliases and one copy of its files, even in a diamond.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use fa_codebase_parser::{Codebase, FileKind, Root, discover, find_workspace};

use crate::configuration;

#[derive(Debug)]
pub(crate) struct Libraries {
	pub directories: Vec<PathBuf>,
	aliases: Vec<BTreeMap<String, usize>>,
	modules: Vec<Vec<String>>,
}

struct Source {
	directory: PathBuf,
	text: String,
}

type Manifest = BTreeMap<String, Source>;

fn read(directory: &Path, workspace: Option<&Path>) -> Result<Manifest, String> {
	if !directory.join("dependencies.fa").is_file() {
		return Ok(Manifest::new());
	}
	configuration::evaluate(directory, "dependencies.fa", workspace, |value| {
		let Some(fields) = value.fields() else {
			return Err("error[E-TYPE-1]: dependencies must be an object".into());
		};
		let mut sources = Manifest::new();
		for (name, value) in fields {
			let Some(text) = value.text() else {
				return Err(format!(
					"error[E-TYPE-1]: dependency `{name}` needs a source string"
				));
			};
			sources.insert(
				name.to_owned(),
				Source {
					directory: directory.to_owned(),
					text,
				},
			);
		}
		Ok(sources)
	})
}

impl Source {
	fn error(&self, name: &str, code: &str, message: &str) -> String {
		format!(
			"{}: error[{code}]: dependency `{name}` = {:?} {message}",
			self.directory.join("dependencies.fa").display(),
			self.text
		)
	}

	fn resolve(&self, name: &str, workspace: Option<&Path>) -> Result<PathBuf, String> {
		if self.text.contains(':') || Path::new(&self.text).is_absolute() {
			return Err(self.error(name, "E-LEVEL-1", "requires external dependency resolution"));
		}
		let invalid = || self.error(name, "DEP008", "must name a workspace package");
		let directory = self
			.directory
			.join(&self.text)
			.canonicalize()
			.map_err(|_| invalid())?;
		if self.text.is_empty() || !directory.join("package.fa").is_file() {
			return Err(invalid());
		}
		let Some(workspace) = workspace else {
			return Err(self.error(name, "E-LEVEL-1", "requires a lockfile outside a workspace"));
		};
		let parent = discover(directory.parent().ok_or_else(invalid)?);
		if !directory.starts_with(workspace.join("packages"))
			|| parent.package.is_some()
			|| parent.workspace.as_deref() != Some(workspace)
		{
			return Err(invalid());
		}
		Ok(directory)
	}
}

pub(crate) fn check(directory: &Path) -> Result<(), String> {
	let file = directory.join("dependencies.fa");
	if !file.is_file() {
		return Err(format!("cannot read {}", file.display()));
	}
	if directory.join("package.fa").is_file() {
		let codebase = Codebase::scan_package(directory).map_err(|error| error.to_string())?;
		Libraries::load(directory, &codebase)?;
	} else {
		let workspace = find_workspace(directory);
		for (name, source) in read(directory, None)? {
			source.resolve(&name, workspace.as_deref())?;
		}
	}
	Ok(())
}

impl Libraries {
	pub fn load(directory: &Path, package: &Codebase) -> Result<Self, String> {
		let directory = directory
			.canonicalize()
			.map_err(|error| error.to_string())?;
		let workspace = find_workspace(&directory);
		let workspace = workspace.as_deref();
		let shared = workspace
			.map(|root| read(root, None))
			.transpose()?
			.unwrap_or_default();
		let mut libraries = Self {
			directories: vec![directory],
			aliases: Vec::new(),
			modules: vec![Vec::new()],
		};
		while libraries.aliases.len() < libraries.directories.len() {
			let index = libraries.aliases.len();
			let directory = &libraries.directories[index];
			let local = read(directory, workspace)?;
			let library;
			let codebase = if index == 0 {
				package
			} else {
				library = scan_library(directory, workspace)?;
				libraries.modules.push(
					library
						.files
						.iter()
						.filter(|file| file.kind == FileKind::Module)
						.map(|file| file.path.clone())
						.collect(),
				);
				&library
			};
			libraries.add_aliases(codebase, workspace, &local, &shared)?;
		}
		Ok(libraries)
	}

	fn add_aliases(
		&mut self,
		codebase: &Codebase,
		workspace: Option<&Path>,
		local: &Manifest,
		shared: &Manifest,
	) -> Result<(), String> {
		let mut aliases = BTreeMap::new();
		let inherited = shared.iter().filter(|(name, _)| !local.contains_key(*name));
		for (name, source) in local.iter().chain(inherited) {
			if name == "library"
				|| [Root::Library, Root::Application, Root::Scripts]
					.into_iter()
					.any(|root| {
						codebase
							.root_folder(root)
							.and_then(|folder| codebase.member(folder, name))
							.is_some()
					}) {
				return Err(source.error(name, "DEP005", "conflicts with a package root entry"));
			}
			let path = source.resolve(name, workspace)?;
			let id = self
				.directories
				.iter()
				.position(|other| other == &path)
				.unwrap_or_else(|| {
					self.directories.push(path);
					self.directories.len() - 1
				});
			aliases.insert(name.clone(), id);
		}
		self.aliases.push(aliases);
		Ok(())
	}

	/// Test-only dependencies should not be compiled into an application.
	/// Follow direct mentions from the selected files through their libraries.
	pub fn codebase<'a>(
		&'a self,
		files: impl Iterator<Item = &'a str>,
	) -> Result<Codebase, String> {
		let mut paths: Vec<_> = files.map(|name| (0, name)).collect();
		let mut reached = HashSet::from([0]);
		let mut next = 0;
		while next < paths.len() {
			let (index, path) = paths[next];
			next += 1;
			let aliases = &self.aliases[index];
			if aliases.is_empty() {
				continue;
			}
			let file = self.directories[index].join(path);
			let source = fs::read_to_string(&file)
				.map_err(|error| format!("cannot read {}: {error}", file.display()))?;
			for name in crate::project::mentioned_names(&source) {
				if let Some(&target) = aliases.get(&name)
					&& reached.insert(target)
				{
					paths.extend(
						self.modules[target]
							.iter()
							.map(|name| (target, name.as_str())),
					);
				}
			}
		}
		Ok(Codebase::from_packages(paths, self.aliases.clone()))
	}
}

fn scan_library(directory: &Path, workspace: Option<&Path>) -> Result<Codebase, String> {
	let config = crate::Configuration::load(directory, workspace)?;
	if !config.targets.iter().any(|target| target == "bun") {
		return Err(format!(
			"{}: error[DEP009]: `{}` does not support the target `bun`",
			directory.display(),
			config.name
		));
	}
	Codebase::scan_library(directory).map_err(|error| error.to_string())
}
