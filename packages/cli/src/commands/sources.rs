//! Choose projects before compiling. Explicit files outside package roots
//! keep their own standalone discovery, even inside a workspace.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use fa_driver::{Compilation, Package, Project, Target};

use crate::arguments::Selection;

use super::{Failure, write};

pub(super) fn cwd() -> Result<PathBuf, Failure> {
	env::current_dir().map_err(|error| Failure::Message(error.to_string()))
}

pub fn packages(name: Option<&str>) -> Result<Option<Vec<Package>>, Failure> {
	fa_driver::packages(&cwd()?, name).map_err(Failure::Message)
}

fn selected(command: &str, name: Option<&str>) -> Result<Vec<Package>, Failure> {
	packages(name)?.ok_or_else(|| {
		Failure::Message(match name {
			Some(name) => format!("no package named `{name}`"),
			None => format!("`fa {command}` needs a file"),
		})
	})
}

pub fn compile(project: Project, checks: bool) -> Result<Compilation, Failure> {
	let result = project.compile(Target::JavaScript, checks)?;
	eprint!("{}", result.rendered_diagnostics());
	Ok(result)
}

pub fn compile_file(
	file: &str,
	checks: Option<bool>,
	default: bool,
) -> Result<(Compilation, u64), Failure> {
	let path = Path::new(file);
	if let Some((package, relative)) =
		Package::containing(&cwd()?.join(path)).map_err(Failure::Message)?
	{
		let compilation = compile_member(&package, &relative, checks, default)?;
		return Ok((compilation, package.config.timeout_ms));
	}
	let project = Project::standalone(path)
		.map_err(|error| Failure::Message(format!("cannot read {file}: {error}")))?;
	Ok((compile(project, checks.unwrap_or(default))?, 5000))
}

pub fn compile_member(
	package: &Package,
	path: &str,
	checks: Option<bool>,
	default: bool,
) -> Result<Compilation, Failure> {
	let project = package.project(path).map_err(Failure::Message)?;
	compile(
		project,
		checks.or(package.config.overflow_checks).unwrap_or(default),
	)
}

pub fn check(selection: Selection) -> Result<(), Failure> {
	let mut failed = false;
	match selection {
		Selection::File(file) => failed = compile_file(&file, None, true)?.0.has_errors(),
		Selection::Packages(name) => {
			for package in selected("check", name.as_deref())? {
				for path in package.check_entries().map_err(Failure::Message)? {
					failed |= compile_member(&package, path, None, true)?.has_errors();
				}
			}
		}
	}
	if failed {
		return Err(Failure::Reported);
	}
	Ok(())
}

fn javascript(compiled: Compilation) -> Result<String, Failure> {
	let program = compiled.program.ok_or(Failure::Reported)?;
	Ok(fa_driver::javascript(&program)?)
}

pub fn runnable(selection: Selection, checks: Option<bool>) -> Result<String, Failure> {
	let compilation = match selection {
		Selection::File(file) => compile_file(&file, checks, true)?.0,
		Selection::Packages(name) => {
			let packages = selected("run", name.as_deref())?;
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
			compile_member(package, path, checks, true)?
		}
	};
	javascript(compilation)
}

pub fn build(
	selection: Selection,
	output: Option<&str>,
	checks: Option<bool>,
) -> Result<(), Failure> {
	match selection {
		Selection::File(file) => {
			let source = Path::new(&file);
			let name = source.file_stem().unwrap_or_default().to_string_lossy();
			emit(
				compile_file(&file, checks, false)?.0,
				&name,
				output,
				source.with_file_name("build"),
			)?;
		}
		Selection::Packages(name) => {
			for package in selected("build", name.as_deref())? {
				if let Some(path) = package.application().map_err(Failure::Message)? {
					let compiled = compile_member(&package, path, checks, false)?;
					emit(
						compiled,
						"main",
						output,
						package.directory.join(package.config.output),
					)?;
				}
			}
		}
	}
	Ok(())
}

fn emit(
	compiled: Compilation,
	name: &str,
	output: Option<&str>,
	default: PathBuf,
) -> Result<(), Failure> {
	let module = javascript(compiled)?;
	let directory = output.map_or(default, PathBuf::from).join("bun");
	fs::create_dir_all(&directory).map_err(|error| {
		Failure::Message(format!("cannot create {}: {error}", directory.display()))
	})?;
	write(&directory.join(format!("{name}.js")), &module)
}
