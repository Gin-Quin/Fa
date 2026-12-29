//! Evaluate each configuration file once. Keep only written options until
//! workspace, package and target-specific overrides have been combined.

use std::fs;
use std::path::Path;

use fa_checker::configuration::{self as schema, Initial, Shape};
use fa_codebase_parser::{Codebase, Layout, find_workspace};
use fa_interpreter::Evaluated;

use crate::settings::Settings;
use crate::{Project, Target, target_name};

/// The first of the default targets.
pub(crate) const FIRST_TARGET: Target = Target::Web;

/// The settings of a package for one target.
#[derive(Debug)]
pub struct Configuration {
	pub target: Target,
	pub name: String,
	pub targets: Vec<String>,
	pub entry: String,
	/// What displays a component, when it is not the default of the target.
	pub renderer: Option<String>,
	pub output: String,
	pub overflow_checks: Option<bool>,
	pub include: Vec<String>,
	pub timeout_ms: u64,
	/// All that the files write, for the values of `std.package` and of its neighbors.
	pub(crate) settings: Settings,
}

/// Evaluate workspace defaults once per command, even for an empty workspace.
pub(crate) struct Workspace<'a> {
	root: Option<&'a Path>,
	target: Target,
	defaults: Settings,
}

impl<'a> Workspace<'a> {
	pub(crate) fn load(root: Option<&'a Path>, target: Target) -> Result<Self, String> {
		let defaults = root
			.map(|path| read(path, "workspace.fa", None))
			.transpose()?
			.unwrap_or_default();
		Ok(Self {
			root,
			target,
			defaults,
		})
	}

	pub(crate) fn package(&self, directory: &Path) -> Result<Configuration, String> {
		let package = read(directory, "package.fa", self.root)?;
		Configuration::merge(directory, self.defaults.clone(), package, self.target)
	}
}

impl Configuration {
	/// Check an explicitly named configuration in its own root. No package
	/// application or script is involved in this check.
	pub fn check_file(path: &Path) -> Result<bool, String> {
		let Some(directory) = path.parent() else {
			return Ok(false);
		};
		match path.file_name().and_then(|name| name.to_str()) {
			Some("workspace.fa") => {
				Workspace::load(Some(directory), FIRST_TARGET)?;
			}
			Some("package.fa") => {
				Self::load(directory, find_workspace(directory).as_deref(), None)?;
			}
			Some("dependencies.fa")
				if directory.join("package.fa").is_file()
					|| directory.join("workspace.fa").is_file() =>
			{
				crate::dependencies::check(directory)?
			}
			_ => return Ok(false),
		}
		Ok(true)
	}

	/// Without a target, the configuration is for the first one that the package names.
	pub fn load(
		directory: &Path,
		workspace: Option<&Path>,
		target: impl Into<Option<Target>>,
	) -> Result<Self, String> {
		match target.into() {
			Some(target) => Workspace::load(workspace, target)?.package(directory),
			None => {
				let first = Workspace::load(workspace, FIRST_TARGET)?.package(directory)?;
				first.for_its_target(directory, workspace)
			}
		}
	}

	/// The same configuration for the first target that it names.
	pub(crate) fn for_its_target(
		self,
		directory: &Path,
		workspace: Option<&Path>,
	) -> Result<Self, String> {
		match self.known_targets().first() {
			Some(&target) if target != self.target => {
				Workspace::load(workspace, target)?.package(directory)
			}
			_ => Ok(self),
		}
	}

	pub(crate) fn names_targets(&self) -> bool {
		self.settings.list("targets").is_some()
	}

	/// The targets that it has, of those that the compiler has.
	pub(crate) fn known_targets(&self) -> Vec<Target> {
		let known = |name: &String| {
			let mut all = [Target::Web, Target::Bun, Target::Native].into_iter();
			all.find(|&target| target_name(target) == name)
		};
		let mut targets = Vec::new();
		for target in self.targets.iter().filter_map(known) {
			if !targets.contains(&target) {
				targets.push(target);
			}
		}
		targets
	}

	fn merge(
		directory: &Path,
		mut defaults: Settings,
		mut package: Settings,
		target: Target,
	) -> Result<Self, String> {
		let Some(name) = package.text("name") else {
			return Err(format!(
				"{}: error[STR001]: the package needs a name",
				directory.join("package.fa").display()
			));
		};
		let of_target = |settings: &mut Settings| {
			let overrides = settings.remove("overrides");
			overrides.and_then(|mut overrides| overrides.remove(target_name(target)))
		};
		let overrides = [of_target(&mut defaults), of_target(&mut package)];
		let mut settings = defaults;
		settings.replace(package);
		for layer in overrides.into_iter().flatten() {
			settings.replace(layer);
		}
		let (build, test) = (settings.object("build"), settings.object("test"));
		let targets = settings.list("targets");
		let include = test.and_then(|test| test.list("include"));
		Ok(Self {
			target,
			name,
			targets: targets.unwrap_or_else(|| strings(schema::DEFAULT_TARGETS)),
			entry: (settings.text("entry")).unwrap_or_else(|| schema::ENTRY.into()),
			renderer: settings.text("renderer"),
			output: (build.and_then(|build| build.text("output")))
				.unwrap_or_else(|| schema::OUTPUT.into()),
			overflow_checks: build.and_then(|build| build.boolean("overflowChecks")),
			include: include.unwrap_or_else(|| strings(schema::TESTS)),
			timeout_ms: (test.and_then(|test| test.number("timeout"))).unwrap_or(schema::TIMEOUT),
			settings,
		})
	}
}

fn read(directory: &Path, file: &str, workspace: Option<&Path>) -> Result<Settings, String> {
	let shape = if file == "workspace.fa" {
		"WorkspaceConfiguration"
	} else {
		"PackageConfiguration"
	};
	evaluate(directory, file, workspace, |value| {
		check_object(shape, value)?;
		Ok(Settings::read(value).unwrap_or_default())
	})
}

pub(crate) fn evaluate<T: Send>(
	directory: &Path,
	file: &str,
	workspace: Option<&Path>,
	inspect: impl FnOnce(Evaluated<'_>) -> Result<T, String> + Send,
) -> Result<T, String> {
	let path = directory.join(file);
	let error = |error: std::io::Error| format!("cannot read {}: {error}", path.display());
	let mut paths = vec![file.to_owned()];
	for (prefix, folder) in
		std::iter::once(("", directory)).chain(workspace.map(|path| ("workspace/", path)))
	{
		for entry in fs::read_dir(folder).map_err(error)? {
			let entry = entry.map_err(error)?;
			let name = entry.file_name().to_string_lossy().into_owned();
			if entry.file_type().map_err(error)?.is_file()
				&& name.ends_with(".fa")
				&& !name.ends_with(".test.fa")
				&& !matches!(
					name.as_str(),
					"package.fa" | "workspace.fa" | "dependencies.fa"
				) {
				paths.push(format!("{prefix}{name}"));
			}
		}
	}
	let codebase = Codebase::from_paths(Layout::Package, paths.iter().map(String::as_str), None);
	let entry = codebase.file_by_path(file).expect("configuration file");
	let project = Project::load_from(codebase, entry, Vec::new(), |source| {
		let name = &source.path;
		match (workspace, name.strip_prefix("workspace/")) {
			(Some(path), Some(relative)) => path.join(relative),
			_ => directory.join(name),
		}
	})
	.map_err(error)?;
	let compilation = project
		.compile(Target::Bun, true)
		.map_err(|error| error.to_string())?;
	let Some(program) = &compilation.program else {
		return Err(compilation.rendered_diagnostics().trim_end().to_owned());
	};
	let mut errors = Vec::new();
	fa_interpreter::evaluate(program, &mut errors, inspect)
		.map_err(|_| {
			format!(
				"{}: error[CFG007]: {}",
				path.display(),
				String::from_utf8_lossy(&errors).trim_end()
			)
		})?
		.map_err(|message| format!("{}: {message}", path.display()))
}

fn strings(values: &[&str]) -> Vec<String> {
	values.iter().map(|value| (*value).to_owned()).collect()
}

fn field<'a>(value: Evaluated<'a>, name: &str) -> Option<Evaluated<'a>> {
	value
		.fields()?
		.find(|(key, _)| *key == name)
		.map(|(_, item)| item)
		.filter(|item| !item.is_none())
}

fn check_object(shape: &str, value: Evaluated) -> Result<(), String> {
	let settings = schema::settings(shape).expect("configuration schema");
	let Some(fields) = value.fields() else {
		return Err(format!("error[E-TYPE-1]: expected a {shape} object"));
	};
	let workspace = shape == "WorkspaceConfiguration";
	for (name, value) in fields {
		let Some(&(_, ty, initial)) = settings.iter().find(|(key, ..)| *key == name) else {
			return Err(format!("error[E-OBJ-1]: unknown {shape} field `{name}`"));
		};
		if value.is_none() && (workspace || initial == Initial::Optional) {
			continue;
		}
		let valid = match ty {
			Shape::Text => value.text().is_some(),
			Shape::Boolean => value.boolean().is_some(),
			Shape::Positive(limit) => value
				.integer()
				.is_some_and(|n| n >= 1 && n <= i128::from(limit)),
			Shape::Strings => value
				.items()
				.is_some_and(|mut items| items.all(|item| item.text().is_some())),
			Shape::Targets => value.items().is_some_and(|mut items| {
				items.all(|item| {
					item.text()
						.is_some_and(|text| schema::TARGETS.contains(&text.as_str()))
				})
			}),
			Shape::Object(nested) => {
				check_object(nested, value)?;
				true
			}
		};
		if !valid {
			return Err(format!(
				"error[E-TYPE-1]: invalid value for {shape} field `{name}`"
			));
		}
	}
	if !workspace {
		for &(name, _, initial) in settings {
			if initial == Initial::Required && field(value, name).is_none() {
				return Err(format!("error[STR001]: {shape} needs a `{name}` field"));
			}
		}
	}
	Ok(())
}
