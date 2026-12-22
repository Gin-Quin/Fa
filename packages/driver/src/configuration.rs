//! Evaluate each configuration file once. Keep only written options until
//! workspace, package and target-specific overrides have been combined.

use std::fs;
use std::path::Path;

use fa_codebase_parser::{Codebase, Layout};
use fa_interpreter::Evaluated;

use crate::{Project, Target};

#[derive(Debug)]
pub struct Configuration {
	pub name: String,
	pub targets: Vec<String>,
	pub entry: String,
	pub output: String,
	pub overflow_checks: Option<bool>,
	pub include: Vec<String>,
	pub timeout_ms: u64,
}

#[derive(Default)]
struct File {
	name: Option<String>,
	targets: Option<Vec<String>>,
	base: Options,
	bun: Options,
}

#[derive(Default)]
struct Options {
	entry: Option<String>,
	output: Option<String>,
	overflow_checks: Option<bool>,
	include: Option<Vec<String>>,
	timeout_ms: Option<u64>,
}

impl Configuration {
	/// The settings used by the current JavaScript command-line target.
	pub fn load(directory: &Path, workspace: Option<&Path>) -> Result<Self, String> {
		let defaults = workspace
			.map(|root| read(root, "workspace.fa", None))
			.transpose()?
			.unwrap_or_default();
		let package = read(directory, "package.fa", workspace)?;
		let Some(name) = package.name else {
			return Err(format!(
				"{}: error[STR001]: the package needs a name",
				directory.join("package.fa").display()
			));
		};
		let targets = package
			.targets
			.or(defaults.targets)
			.unwrap_or_else(|| ["web", "bun", "native"].map(str::to_owned).into());
		let mut result = Self {
			name,
			targets,
			entry: "application/main.fa".into(),
			output: "build".into(),
			overflow_checks: None,
			include: vec!["**/*.test.fa".into()],
			timeout_ms: 5000,
		};
		for options in [defaults.base, package.base, defaults.bun, package.bun] {
			if let Some(entry) = options.entry {
				result.entry = entry;
			}
			if let Some(output) = options.output {
				result.output = output;
			}
			if let Some(checks) = options.overflow_checks {
				result.overflow_checks = Some(checks);
			}
			if let Some(include) = options.include {
				result.include = include;
			}
			if let Some(timeout) = options.timeout_ms {
				result.timeout_ms = timeout;
			}
		}
		Ok(result)
	}
}

fn read(directory: &Path, file: &str, workspace: Option<&Path>) -> Result<File, String> {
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
	let project = Project::load_from(codebase, entry, |name| {
		match (workspace, name.strip_prefix("workspace/")) {
			(Some(path), Some(relative)) => path.join(relative),
			_ => directory.join(name),
		}
	})
	.map_err(error)?;
	let compilation = project
		.compile(Target::JavaScript, true)
		.map_err(|error| error.to_string())?;
	let Some(program) = &compilation.program else {
		return Err(compilation.rendered_diagnostics().trim_end().to_owned());
	};
	let mut errors = Vec::new();
	fa_interpreter::evaluate(program, &mut errors, File::read)
		.map_err(|_| {
			format!(
				"{}: error[CFG007]: {}",
				path.display(),
				String::from_utf8_lossy(&errors).trim_end()
			)
		})?
		.map_err(|message| format!("{}: {message}", path.display()))
}

const TARGETS: &[&str] = &[
	"web",
	"bun",
	"node",
	"native",
	"wasm",
	"native-linux",
	"native-windows",
	"native-macos",
	"native-linux-arm64",
	"native-windows-arm64",
	"native-macos-arm64",
];

fn expected(field: &str, ty: &str) -> String {
	format!("error[E-TYPE-1]: expected {ty} for configuration field `{field}`")
}

fn unknown(field: &str) -> String {
	format!("error[E-OBJ-1]: unknown configuration field `{field}`")
}

fn object<'a>(
	name: &str,
	value: Evaluated<'a>,
) -> Result<impl Iterator<Item = (&'a str, Evaluated<'a>)>, String> {
	value.fields().ok_or_else(|| expected(name, "an object"))
}

fn text(name: &str, value: Evaluated) -> Result<String, String> {
	value.text().ok_or_else(|| expected(name, "a String"))
}

fn texts(name: &str, value: Evaluated) -> Result<Vec<String>, String> {
	value
		.items()
		.ok_or_else(|| expected(name, "an Array of strings"))?
		.map(|item| text(name, item))
		.collect()
}

fn boolean(name: &str, value: Evaluated) -> Result<bool, String> {
	value.boolean().ok_or_else(|| expected(name, "a Boolean"))
}

fn positive(name: &str, value: Evaluated, limit: u64) -> Result<u64, String> {
	value
		.integer()
		.filter(|n| *n >= 1 && *n <= i128::from(limit))
		.map(|n| n.as_u64())
		.ok_or_else(|| expected(name, &format!("an Integer from 1 to {limit}")))
}

impl File {
	fn read(export: Evaluated) -> Result<Self, String> {
		let mut file = File::default();
		for (name, value) in object("configuration", export)? {
			match name {
				"name" => file.name = Some(text(name, value)?),
				"targets" => {
					let targets = texts(name, value)?;
					if let Some(bad) = targets.iter().find(|t| !TARGETS.contains(&t.as_str())) {
						return Err(format!("error[E-TYPE-1]: unknown target `{bad}`"));
					}
					file.targets = Some(targets);
				}
				"version" | "description" | "license" | "repository" => {
					if !value.is_none() {
						text(name, value)?;
					}
				}
				"authors" => {
					texts(name, value)?;
				}
				"overrides" => {
					for (target, fields) in object(name, value)? {
						if !TARGETS.contains(&target) {
							return Err(unknown(target));
						}
						if fields.is_none() {
							continue;
						}
						let mut options = Options::default();
						for (option, value) in object(target, fields)? {
							options.read(option, value)?;
						}
						if target == "bun" {
							file.bun = options;
						}
					}
				}
				_ => file.base.read(name, value)?,
			}
		}
		Ok(file)
	}
}

impl Options {
	fn read(&mut self, name: &str, value: Evaluated) -> Result<(), String> {
		match name {
			"entry" => self.entry = Some(text(name, value)?),
			"build" => {
				for (field, value) in object(name, value)? {
					match field {
						"output" => self.output = Some(text(field, value)?),
						"overflowChecks" => {
							if !value.is_none() {
								self.overflow_checks = Some(boolean(field, value)?);
							}
						}
						"asynchronous" if value.is_none() => {}
						"optimize" | "sourceMaps" | "minify" | "asynchronous" => {
							boolean(field, value)?;
						}
						"link" | "libraryPaths" => {
							texts(field, value)?;
						}
						"cLibrary" => {
							if !value.is_none() {
								for (key, value) in object(field, value)? {
									match key {
										"header" | "prefix" | "api" => {
											text(key, value)?;
										}
										_ => return Err(unknown(key)),
									}
								}
							}
						}
						_ => return Err(unknown(field)),
					}
				}
			}
			"test" => {
				for (field, value) in object(name, value)? {
					match field {
						"include" => self.include = Some(texts(field, value)?),
						"timeout" => self.timeout_ms = Some(positive(field, value, (1 << 53) - 1)?),
						_ => return Err(unknown(field)),
					}
				}
			}
			"develop" => {
				for (field, value) in object(name, value)? {
					match field {
						"port" => {
							positive(field, value, 65535)?;
						}
						"open" | "hotReload" => {
							boolean(field, value)?;
						}
						_ => return Err(unknown(field)),
					}
				}
			}
			_ => return Err(unknown(name)),
		}
		Ok(())
	}
}
