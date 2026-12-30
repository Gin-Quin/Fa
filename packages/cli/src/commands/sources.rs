//! Choose projects before compiling. Explicit files outside package roots
//! keep their own standalone discovery, even inside a workspace.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use fa_driver::{
	Compilation, Configuration, Package, Program, Project, Session, Target, target_name,
};

use crate::arguments::{Selection, Settings};

use super::Failure;
use super::executable::{emit, file_name};

pub(super) fn cwd() -> Result<PathBuf, Failure> {
	env::current_dir().map_err(|error| Failure::Message(error.to_string()))
}

pub fn packages(
	name: Option<&str>,
	target: Option<Target>,
) -> Result<Option<Vec<Package>>, Failure> {
	fa_driver::packages(&cwd()?, name, target).map_err(Failure::Message)
}

fn selected(
	command: &str,
	name: Option<&str>,
	target: Option<Target>,
) -> Result<Vec<Package>, Failure> {
	packages(name, target)?.ok_or_else(|| {
		Failure::Message(match name {
			Some(name) => format!("no package named `{name}`"),
			None => format!("`fa {command}` needs a file"),
		})
	})
}

fn compile(
	session: &mut Session,
	project: Project,
	target: Target,
	checks: bool,
) -> Result<Compilation, Failure> {
	let result = project.compile_in(session, target, checks)?;
	eprint!("{}", result.rendered_diagnostics());
	Ok(result)
}

fn standalone(file: &str) -> Result<Project, Failure> {
	Project::standalone(Path::new(file))
		.map_err(|error| Failure::Message(format!("cannot read {file}: {error}")))
}

pub fn compile_file(
	session: &mut Session,
	file: &str,
	settings: Settings,
	default: bool,
) -> Result<(Compilation, u64), Failure> {
	let path = Path::new(file);
	if let Some((package, relative)) =
		Package::containing(&cwd()?.join(path), settings.target).map_err(Failure::Message)?
	{
		let compilation = compile_member(session, &package, &relative, settings, default)?;
		return Ok((compilation, package.config.timeout_ms));
	}
	let checks = settings.overflow_checks.unwrap_or(default);
	let compilation = compile(session, standalone(file)?, settings.target, checks)?;
	Ok((compilation, 5000))
}

pub fn compile_member(
	session: &mut Session,
	package: &Package,
	path: &str,
	settings: Settings,
	default: bool,
) -> Result<Compilation, Failure> {
	let project = package.project(path).map_err(Failure::Message)?;
	let checks = settings.overflow_checks.or(package.config.overflow_checks);
	compile(session, project, settings.target, checks.unwrap_or(default))
}

pub fn check(
	session: &mut Session,
	selection: Selection,
	target: Option<Target>,
) -> Result<(), Failure> {
	let of_package = || match target {
		Some(_) => {
			let message = "a package is checked for each of its targets: remove `--target`";
			Err(Failure::Message(message.to_owned()))
		}
		None => Ok(()),
	};
	let mut failed = false;
	match selection {
		Selection::File(file) => {
			let path = cwd()?.join(&file);
			if !Configuration::check_file(&path).map_err(Failure::Message)? {
				failed = match Package::containing(&path, None).map_err(Failure::Message)? {
					Some((package, relative)) => {
						of_package()?;
						check_package(session, package, Some(&relative))?
					}
					None => {
						let project = standalone(&file)?;
						let target = target.unwrap_or_else(|| project.target_alone());
						compile(session, project, target, true)?.has_errors()
					}
				};
			}
		}
		Selection::Packages(name) => {
			of_package()?;
			for package in selected("check", name.as_deref(), None)? {
				failed |= check_package(session, package, None)?;
			}
		}
	}
	if failed {
		return Err(Failure::Reported);
	}
	Ok(())
}

/// Checks one file or all those of the package, for each of its targets. Says once what several targets say, and
/// names them when it does not hold for all.
fn check_package(
	session: &mut Session,
	package: Package,
	file: Option<&str>,
) -> Result<bool, Failure> {
	let mut packages = package.for_other_targets().map_err(Failure::Message)?;
	packages.insert(0, package);
	let mut failed = false;
	let mut said: Vec<(String, Vec<&str>)> = Vec::new();
	for package in &packages {
		let target = package.config.target;
		let scripts = package.for_scripts().map_err(Failure::Message)?;
		let entries = file.map_or_else(|| package.check_entries(), |file| Ok(vec![file]));
		for path in entries.map_err(Failure::Message)? {
			let is_script = path.starts_with("scripts/") || fa_driver::is_test_file(path);
			let package = scripts.as_ref().filter(|_| is_script).unwrap_or(package);
			let project = package.project(path).map_err(Failure::Message)?;
			let checks = package.config.overflow_checks.unwrap_or(true);
			let compilation = project.compile_in(session, package.config.target, checks)?;
			failed |= compilation.has_errors();
			for text in compilation.each_rendered_diagnostic() {
				match said.iter_mut().find(|(known, _)| *known == text) {
					Some((_, targets)) if targets.contains(&target_name(target)) => {}
					Some((_, targets)) => targets.push(target_name(target)),
					None => said.push((text, vec![target_name(target)])),
				}
			}
		}
	}
	for (text, targets) in said {
		eprint!("{text}");
		if targets.len() < packages.len() {
			eprintln!("  only for {}", targets.join(" and "));
		}
	}
	Ok(failed)
}

fn program(compiled: Compilation) -> Result<Program, Failure> {
	compiled.program.ok_or(Failure::Reported)
}

pub fn runnable(
	session: &mut Session,
	selection: Selection,
	settings: Settings,
) -> Result<Program, Failure> {
	let compilation = match selection {
		Selection::File(file) => compile_file(session, &file, settings, true)?.0,
		Selection::Packages(name) => {
			let packages = selected("run", name.as_deref(), Some(settings.target))?;
			let [package] = packages.as_slice() else {
				return Err(Failure::Message("choose one package to run".into()));
			};
			let path = package
				.application()
				.map_err(Failure::Message)?
				.ok_or_else(|| {
					Failure::Message(format!(
						"package `{}` has no application",
						package.config.name
					))
				})?;
			compile_member(session, package, path, settings, true)?
		}
	};
	program(compilation)
}

pub fn build(
	session: &mut Session,
	selection: Selection,
	output: Option<&str>,
	settings: Settings,
) -> Result<(), Failure> {
	let target = settings.target;
	match selection {
		Selection::File(file) => {
			let source = Path::new(&file);
			let name = source.file_stem().unwrap_or_default().to_string_lossy();
			let program = program(compile_file(session, &file, settings, false)?.0)?;
			let output = output.map_or_else(|| source.with_file_name("build"), PathBuf::from);
			let path = directory(output, target)?.join(file_name(&name, target));
			emit(session, (&name, &program), target, true, &path)?;
		}
		Selection::Packages(name) => {
			let packages = selected("build", name.as_deref(), Some(target))?;
			let current = cwd()?;
			let mut planned = BTreeMap::new();
			for package in &packages {
				let Some(path) = package.application().map_err(Failure::Message)? else {
					// Workspace builds select only applications. Selecting the
					// library itself checks its modules without emitting code.
					if (name.is_some() || current.starts_with(&package.directory))
						&& let Some(path) = package.library()
						&& compile_member(session, package, path, settings, false)?.has_errors()
					{
						return Err(Failure::Reported);
					}
					continue;
				};
				let program = program(compile_member(session, package, path, settings, false)?)?;
				let folder = match output {
					Some(path) if packages.len() == 1 => PathBuf::from(path),
					Some(path) => package.directory.join(path),
					None => package.directory.join(&package.config.output),
				};
				// Canonicalize after creating the directory so distinct relative
				// paths to one destination are detected before writing any module.
				let path = directory(folder, target)?;
				let path = path
					.canonicalize()
					.map_err(|error| {
						Failure::Message(format!("cannot resolve {}: {error}", path.display()))
					})?
					.join(application(&package.config.name, target));
				let name = &package.config.name;
				if let Some((other, _)) = planned.insert(path.clone(), (name, program)) {
					return Err(Failure::Message(format!(
						"packages {other} and {name} both write {}. Choose separate output directories or build one package at a time",
						path.display()
					)));
				}
			}
			for (path, (name, program)) in planned {
				emit(session, (name, &program), target, true, &path)?;
			}
		}
	}
	Ok(())
}

/// The entry of a JavaScript build and a page have one name. An executable has that of its package.
fn application(package: &str, target: Target) -> String {
	match target {
		Target::Bun => file_name("main", target),
		Target::Web => file_name("index", target),
		Target::Native => file_name(package, target),
	}
}

fn directory(output: PathBuf, target: Target) -> Result<PathBuf, Failure> {
	let directory = output.join(target_name(target));
	fs::create_dir_all(&directory).map_err(|error| {
		Failure::Message(format!("cannot create {}: {error}", directory.display()))
	})?;
	Ok(directory)
}
