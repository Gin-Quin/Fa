//! Every program of `conformance/level-0/` on every engine: the reference interpreter, and
//! Bun for the JavaScript of both styles. The tests of the checker compare the diagnostics
//! one by one; here a program that announces an error must only give no program.

use std::fs;
use std::path::{Path, PathBuf};

use fa_codegen_js::Style;
use fa_conformance::{Run, run_with_bun};
use fa_driver::{Severity, Target, compile, interpret};

#[test]
fn every_program_of_level_0_does_what_it_announces_on_every_engine() {
	let folder = Path::new(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/../../conformance/level-0"
	));
	let programs = fa_conformance::programs(folder);
	assert!(!programs.is_empty(), "no program in {}", folder.display());
	let mut failures = Vec::new();
	for path in &programs {
		if let Err(message) = check(path) {
			let name = path.strip_prefix(folder).unwrap_or(path).display();
			failures.push(format!("{name}: {message}"));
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
