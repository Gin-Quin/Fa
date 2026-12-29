//! Local dependencies are aliases for workspace libraries. Each package
//! has its own aliases and one copy of its files, even in a diamond.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use fa_codebase_parser::{Codebase, discover, find_workspace};

use crate::settings::Settings;
use crate::{Configuration, Target, configuration, target_name};

#[derive(Debug)]
pub(crate) struct Libraries {
	pub directories: Vec<PathBuf>,
	/// The names of the packages, from the first dependency.
	names: Vec<String>,
	aliases: Vec<BTreeMap<String, usize>>,
	modules: Vec<Vec<String>>,
	/// From the first dependency, like the names.
	pub settings: Vec<Settings>,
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
		let workspace = find_workspace(directory);
		let package = Configuration::load(directory, workspace.as_deref(), None)?;
		Libraries::load(directory, package.target)?;
	} else {
		let workspace = find_workspace(directory);
		for (name, source) in read(directory, None)? {
			source.resolve(&name, workspace.as_deref())?;
		}
	}
	Ok(())
}

impl Libraries {
	pub fn load(directory: &Path, target: Target) -> Result<Self, String> {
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
			names: Vec::new(),
			aliases: Vec::new(),
			modules: vec![Vec::new()],
			settings: Vec::new(),
		};
		while libraries.aliases.len() < libraries.directories.len() {
			let index = libraries.aliases.len();
			let directory = &libraries.directories[index];
			let local = read(directory, workspace)?;
			if index != 0 {
				let (config, library) = scan_library(directory, workspace, target)?;
				libraries.names.push(config.name);
				libraries.settings.push(config.settings);
				libraries.modules.push(
					library
						.files
						.iter()
						.filter(|file| file.kind.is_shared())
						.map(|file| file.path.clone())
						.collect(),
				);
			}
			libraries.add_aliases(workspace, &local, &shared)?;
		}
		Ok(libraries)
	}

	fn add_aliases(
		&mut self,
		workspace: Option<&Path>,
		local: &Manifest,
		shared: &Manifest,
	) -> Result<(), String> {
		let mut aliases = BTreeMap::new();
		let inherited = shared.iter().filter(|(name, _)| !local.contains_key(*name));
		for (name, source) in local.iter().chain(inherited) {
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

	/// Supply the name tables of all dependencies. The checker requests
	/// individual files when resolving a path through these tables.
	pub fn codebase<'a>(&'a self, name: &str, files: impl Iterator<Item = &'a str>) -> Codebase {
		let main = files.map(|name| (0, name));
		let libraries = self
			.modules
			.iter()
			.enumerate()
			.flat_map(|(index, paths)| paths.iter().map(move |name| (index, name.as_str())));
		let mut names = vec![name.to_owned()];
		names.extend(self.names.iter().cloned());
		Codebase::from_packages(main.chain(libraries), self.aliases.clone()).with_names(&names)
	}
}

fn scan_library(
	directory: &Path,
	workspace: Option<&Path>,
	target: Target,
) -> Result<(Configuration, Codebase), String> {
	let config = Configuration::load(directory, workspace, target)?;
	let target = target_name(target);
	if !config.targets.iter().any(|supported| supported == target) {
		return Err(format!(
			"{}: error[DEP009]: `{}` does not support the target `{target}`",
			directory.display(),
			config.name
		));
	}
	let library = Codebase::scan_library(directory).map_err(|error| error.to_string())?;
	Ok((config, library))
}
