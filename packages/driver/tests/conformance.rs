//! Single-file programs and projects, compiled for each target they concern: on the reference
//! interpreter, in both JavaScript styles and in native code without and with optimization. The
//! checker suite compares single-file diagnostics. A project's diagnostics must match by file,
//! line, severity and code.

use std::fs;
use std::path::{Path, PathBuf};

use fa_codegen_js::Style;
use fa_codegen_native::{Linker, Options};
use fa_conformance::{Expectations, Run, on_every_core, run_executable, run_with_bun};
use fa_driver::{Compilation, Program, Project, Severity, Target, compile, interpret};

#[test]
fn every_program_does_what_it_announces_on_every_engine() {
	let mut programs = Vec::new();
	for level in fa_conformance::levels() {
		let found = fa_conformance::programs(&level);
		assert!(!found.is_empty(), "no program in {}", level.display());
		programs.extend(found);
	}
	let failures: Vec<_> = on_every_core(&programs, |path| check(path).err())
		.into_iter()
		.zip(&programs)
		.filter_map(|(message, path)| Some(format!("{}: {}", path.display(), message?)))
		.collect();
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
	let diagnostics: Vec<_> = expected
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
	on_each_target(&expected, |target| {
		let compilation = compile(&source, &file, target).map_err(|error| error.to_string())?;
		check_diagnostics(&compilation, diagnostics.clone())?;
		check_execution(path, &compilation, &expected, target)
	})
}

fn on_each_target(
	expected: &Expectations,
	check: impl Fn(Target) -> Result<(), String>,
) -> Result<(), String> {
	for (target, name) in [
		(Target::Bun, fa_conformance::Target::Bun),
		(Target::Native, fa_conformance::Target::Native),
	] {
		if expected.concern(name) {
			check(target).map_err(|message| format!("target {name:?}: {message}"))?;
		}
	}
	Ok(())
}

fn check_execution(
	path: &Path,
	compilation: &Compilation,
	expected: &Expectations,
	target: Target,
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

	if program.is_whole() && !expected.needs_threads {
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
	}
	match target {
		Target::Bun | Target::Web => run_javascript(path, program, expected),
		Target::Native => run_native(program, expected),
	}
}

fn run_javascript(path: &Path, program: &Program, expected: &Expectations) -> Result<(), String> {
	for (style, name) in [(Style::Direct, "direct"), (Style::Presented, "presented")] {
		let javascript =
			fa_codegen_js::generate(program, style).map_err(|refusal| refusal.to_string())?;
		let javascript = without_slow_turns(&javascript);
		let module = module_path(path, name);
		fs::write(&module, &javascript)
			.map_err(|error| format!("cannot write {}: {error}", module.display()))?;
		expected
			.compare(&run_with_bun(&module))
			.map_err(|message| format!("JavaScript, {name} style: {message}\n{javascript}"))?;
	}
	Ok(())
}

/// A loop gives its turn when the turn lasts, so a slow start of Bun would change the order of the
/// tasks. The programs of a busy machine keep the order they announce.
fn without_slow_turns(javascript: &str) -> String {
	javascript.replace("$tasks.turnStart > 4)", "$tasks.turnStart > 1000)")
}

fn run_native(program: &Program, expected: &Expectations) -> Result<(), String> {
	let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
	let executable = folder.path().join("program");
	for optimize in [false, true] {
		let options = Options {
			optimize,
			// The other run finds the blocks that are never released.
			checked: !optimize,
		};
		Linker::default()
			.build(program, options, &executable)
			.map_err(|failure| format!("{options:?}: {failure}\n{program}"))?;
		expected
			.compare(&run_executable(&executable))
			.map_err(|message| format!("{options:?}: {message}\n{program}"))?;
	}
	Ok(())
}

/// A file of the test's own folder. Its name holds the end of the path of the program, from its
/// level, because the programs run at the same time.
fn module_path(program: &Path, style: &str) -> PathBuf {
	let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("conformance");
	fs::create_dir_all(&folder)
		.unwrap_or_else(|error| panic!("cannot create {}: {error}", folder.display()));
	let program = program.with_extension("");
	let mut steps: Vec<_> = program
		.iter()
		.rev()
		.take(4)
		.map(|step| step.to_string_lossy())
		.collect();
	steps.reverse();
	folder.join(format!("{}.{style}.mjs", steps.join("-")))
}

/// A directory holds one program, with expectations next to the source they describe.
#[test]
fn modules_keep_their_own_names_locations_and_expectations() {
	on_every_core(&fa_conformance::module_programs(), |folder| {
		check_modules(folder).unwrap_or_else(|message| panic!("{}\n{message}", folder.display()));
	});
}

fn check_modules(folder: &Path) -> Result<(), String> {
	let entry = folder.join("main.fa");
	let project = Project::standalone(&entry).unwrap();
	let mut expectations = Expectations::default();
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
			expectations.target = case.target;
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
	on_each_target(&expectations, |target| {
		let compilation = project
			.compile(target, true)
			.map_err(|error| error.to_string())?;
		check_diagnostics(&compilation, expected.clone())?;
		if let Some(program) = &compilation.program {
			round_trip(program);
		}
		check_execution(&entry, &compilation, &expectations, target)
	})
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

/// The text numbers the declarations that the program identifies.
fn round_trip(program: &Program) {
	let text = program.to_string();
	assert_eq!(fa_ir::parse(&text).unwrap().to_string(), text);
}
