//! Single-file programs and projects on the reference interpreter and both
//! JavaScript styles. The checker suite compares single-file diagnostics.
//! A project's diagnostics must match by file, line, severity and code.

use std::fs;
use std::path::{Path, PathBuf};

use fa_codegen_js::Style;
use fa_conformance::{Run, run_with_bun};
use fa_driver::{Compilation, Project, Severity, Target, compile, interpret};

#[test]
fn every_program_does_what_it_announces_on_every_engine() {
	let mut programs = Vec::new();
	for level in fa_conformance::levels() {
		let found = fa_conformance::programs(&level);
		assert!(!found.is_empty(), "no program in {}", level.display());
		programs.extend(found);
	}
	let mut failures = Vec::new();
	for path in &programs {
		if let Err(message) = check(path) {
			failures.push(format!("{}: {message}", path.display()));
		}
	}
	assert!(
		failures.is_empty(),
		"{} of {} programs differ:\n\n{}",
		failures.len(),
		programs.len(),
		failures.join("\n\n")
	);
}

fn check(path: &Path) -> Result<(), String> {
	let source = fs::read_to_string(path).map_err(|error| error.to_string())?;
	let file = path.file_name().unwrap_or_default().to_string_lossy();
	let expected = fa_conformance::expectations(&fa_parser::parse(&source))?;
	let compilation =
		compile(&source, &file, Target::JavaScript).map_err(|error| error.to_string())?;
	let diagnostics = expected
		.diagnostics
		.iter()
		.map(|d| {
			(
				PathBuf::from(file.as_ref()),
				d.line,
				d.severity,
				d.code.clone(),
			)
		})
		.collect();
	check_diagnostics(&compilation, diagnostics)?;
	check_execution(path, compilation, expected)
}

fn check_execution(
	path: &Path,
	compilation: Compilation,
	expected: fa_conformance::Expectations,
) -> Result<(), String> {
	let announces_error = expected
		.diagnostics
		.iter()
		.any(|diagnostic| diagnostic.severity == Severity::Error);
	let Some(program) = &compilation.program else {
		return if announces_error {
			Ok(())
		} else {
			Err(format!(
				"no program:\n{}",
				compilation.rendered_diagnostics()
			))
		};
	};
	if announces_error {
		return Err("the program announces an error and compiles".to_string());
	}

	let mut output = Vec::new();
	let mut errors = Vec::new();
	let exit = interpret(program, &mut output, &mut errors);
	let run = Run {
		standard_output: String::from_utf8_lossy(&output).into_owned(),
		standard_error: String::from_utf8_lossy(&errors).into_owned(),
		exit: Some(exit),
	};
	expected
		.compare(&run)
		.map_err(|message| format!("interpreter: {message}\n{program}"))?;

	for (style, name) in [(Style::Direct, "direct"), (Style::Presented, "presented")] {
		let javascript =
			fa_codegen_js::generate(program, style).map_err(|refusal| refusal.to_string())?;
		let module = module_path(path, name);
		fs::write(&module, &javascript)
			.map_err(|error| format!("cannot write {}: {error}", module.display()))?;
		expected
			.compare(&run_with_bun(&module))
			.map_err(|message| format!("JavaScript, {name} style: {message}\n{javascript}"))?;
	}
	Ok(())
}

/// A file of the test's own folder, named after the folder and the name of the program.
fn module_path(program: &Path, style: &str) -> PathBuf {
	let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("conformance");
	fs::create_dir_all(&folder)
		.unwrap_or_else(|error| panic!("cannot create {}: {error}", folder.display()));
	let name = |path: Option<&Path>| {
		path.and_then(Path::file_stem)
			.unwrap_or_default()
			.to_string_lossy()
			.into_owned()
	};
	folder.join(format!(
		"{}-{}.{style}.mjs",
		name(program.parent()),
		name(Some(program))
	))
}

/// A directory holds one program, with expectations next to the source they describe.
#[test]
fn modules_keep_their_own_names_locations_and_expectations() {
	for folder in fa_conformance::module_programs() {
		check_modules(&folder).unwrap_or_else(|message| panic!("{}\n{message}", folder.display()));
	}
}

fn check_modules(folder: &Path) -> Result<(), String> {
	let entry = folder.join("main.fa");
	let project = Project::standalone(&entry).unwrap();
	let compilation = project
		.compile(Target::JavaScript, true)
		.map_err(|error| error.to_string())?;
	let mut expectations = fa_conformance::Expectations::default();
	let mut expected = Vec::new();
	for file in fa_conformance::programs(folder) {
		let source = fs::read_to_string(&file).unwrap();
		let mut case = fa_conformance::expectations(&fa_parser::parse(&source))?;
		for diagnostic in &case.diagnostics {
			expected.push((
				file.clone(),
				diagnostic.line,
				diagnostic.severity,
				diagnostic.code.clone(),
			));
		}
		expectations.diagnostics.append(&mut case.diagnostics);
		if file == entry {
			expectations.prints = case.prints;
			// A stop names its file relative to the program directory in the fixture.
			for line in &mut case.stderr {
				if let Some(location) = line.strip_prefix("  at ") {
					*line = format!("  at {}", folder.join(location).display());
				}
			}
			expectations.stderr = case.stderr;
			expectations.exit = case.exit;
		}
	}
	check_diagnostics(&compilation, expected)?;
	if let Some(program) = &compilation.program {
		round_trip(program);
		let native = project
			.compile(Target::Native, true)
			.map_err(|error| error.to_string())?;
		let native_program = native
			.program
			.as_ref()
			.ok_or_else(|| format!("no native IR:\n{}", native.rendered_diagnostics()))?;
		round_trip(native_program);
	}
	check_execution(&entry, compilation, expectations)
}

fn check_diagnostics(
	compilation: &Compilation,
	mut expected: Vec<(PathBuf, usize, Severity, String)>,
) -> Result<(), String> {
	for diagnostic in &compilation.diagnostics {
		let (file, line, _) = compilation
			.source_map
			.file_position(&compilation.file, diagnostic.span.start);
		let found = (
			PathBuf::from(file),
			line + 1,
			diagnostic.severity,
			diagnostic.code.unwrap_or("syntax").to_owned(),
		);
		let Some(index) = expected.iter().position(|item| item == &found) else {
			return Err(format!(
				"Unexpected {found:?}\n{}",
				compilation.rendered_diagnostics()
			));
		};
		expected.remove(index);
	}
	if !expected.is_empty() {
		return Err(format!(
			"Missing {expected:?}\n{}",
			compilation.rendered_diagnostics()
		));
	}
	Ok(())
}

fn round_trip(program: &fa_ir::Program) {
	let text = program.to_string();
	assert_eq!(fa_ir::parse(&text).unwrap(), *program, "{text}");
}
