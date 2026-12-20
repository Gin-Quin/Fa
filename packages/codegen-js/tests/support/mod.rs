//! Generating and running JavaScript in both styles.

use std::fs;
use std::path::{Path, PathBuf};

use fa_codegen_js::{Style, generate};
use fa_conformance::run_with_bun;

/// The IR programs of a folder with their text, sorted by path.
pub fn programs(folder: &Path) -> Vec<(PathBuf, String)> {
	let mut programs: Vec<(PathBuf, String)> = fs::read_dir(folder)
		.into_iter()
		.flatten()
		.flatten()
		.map(|entry| entry.path())
		.filter(|path| path.extension().is_some_and(|extension| extension == "ir"))
		.map(|path| {
			let text = fs::read_to_string(&path).unwrap_or_default();
			(path, text)
		})
		.collect();
	programs.sort();
	programs
}

/// Parses, validates and generates a program, or says why it cannot.
pub fn javascript(text: &str, style: Style) -> Result<String, String> {
	let program = fa_ir::parse(text).map_err(|error| format!("does not parse: {error}"))?;
	fa_ir::validate(&program).map_err(|errors| format!("is not valid: {errors:?}"))?;
	generate(&program, style).map_err(|error| format!("is refused: {error}"))
}

/// Runs the program in both styles and compares what each run does with what the program
/// announces in its comments.
pub fn run_in_both_styles(path: &Path, text: &str) -> Result<(), String> {
	let expectations = fa_conformance::expectations_of_lines(text)?;
	for (style, suffix) in [(Style::Direct, "direct"), (Style::Presented, "presented")] {
		let javascript = javascript(text, style)?;
		let stem = path.file_stem().unwrap_or_default().to_string_lossy();
		let parent = path
			.parent()
			.and_then(Path::file_name)
			.unwrap_or_default()
			.to_string_lossy();
		let file = temporary_folder().join(format!("{parent}-{stem}.{suffix}.mjs"));
		fs::write(&file, &javascript)
			.map_err(|error| format!("cannot write {}: {error}", file.display()))?;
		let run = run_with_bun(&file);
		expectations
			.compare(&run)
			.map_err(|message| format!("{suffix} style: {message}\n{javascript}"))?;
		// Stop examples give every line, including whether there is a place.
		if expectations.exit == 101 {
			let expected = expectations.stderr.join("\n") + "\n";
			if run.standard_error != expected {
				return Err(format!(
					"{suffix} style: expected {expected:?}, got {:?}",
					run.standard_error
				));
			}
		}
	}
	Ok(())
}

fn temporary_folder() -> PathBuf {
	let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("codegen-js");
	fs::create_dir_all(&folder)
		.unwrap_or_else(|error| panic!("cannot create {}: {error}", folder.display()));
	folder
}
