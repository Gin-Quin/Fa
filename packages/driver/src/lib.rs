//! The driver of Fa chains the compiler stages for one entry and its sources.
//! `design/driver.md` specifies it.

mod configuration;
mod dependencies;
mod formatting;
mod packages;
mod project;

pub use configuration::Configuration;
pub use formatting::format_sources;
pub use packages::{Package, packages};

pub use project::Project;

use std::env;
use std::fmt::{self, Display, Formatter, Write as _};
use std::io::Write;
use std::path::{Path, PathBuf};

use fa_codegen_js::Style;
use fa_parser::SourceSpan;

pub use fa_checker::{Target, is_test_file};
pub use fa_codegen_native::{Failure as NativeFailure, generate as llvm};
pub use fa_interpreter::{
	run_test as interpret_test, run_with_arguments as interpret_with_arguments,
};
pub use fa_ir::{Program, TestMode};
pub use fa_parser::{Diagnostic, Severity, SourceMap};

/// One entry and its loaded sources compiled for one target.
pub struct Compilation {
	/// The name of the file, as the diagnostics and the stops write it.
	pub file: String,
	/// The diagnostics of the parser, and those of the checker when the syntax is right, in the
	/// order of the source.
	pub diagnostics: Vec<Diagnostic>,
	/// The program, when no diagnostic is an error.
	pub program: Option<fa_ir::Program>,
	pub source_map: SourceMap,
}

/// A bug of the compiler, never of the program it compiles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InternalError(String);

impl InternalError {
	pub fn new(message: String) -> Self {
		Self(message)
	}
}

impl Display for InternalError {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		write!(output, "internal compiler error: {}", self.0)
	}
}

/// Parses, checks and lowers a source file, and validates the program it gives.
pub fn compile(source: &str, file: &str, target: Target) -> Result<Compilation, InternalError> {
	compile_with_overflow_checks(source, file, target, true)
}

/// Selects the handling of possible arithmetic overflow. The checker and its
/// facts are independent of this choice.
pub fn compile_with_overflow_checks(
	source: &str,
	file: &str,
	target: Target,
	overflow_checks: bool,
) -> Result<Compilation, InternalError> {
	let tree = fa_parser::parse(source);
	let checked = (!tree.has_errors()).then(|| fa_checker::check_file(&tree, target, file));
	finish(tree, checked, file, overflow_checks, false)
}

/// One path from a checked program to executable IR, for any number of sources.
fn finish(
	tree: fa_parser::TypedSyntaxTree,
	checked: Option<fa_checker::Checked>,
	file: &str,
	overflow_checks: bool,
	evaluating: bool,
) -> Result<Compilation, InternalError> {
	let mut diagnostics = tree.diagnostics;
	let mut program = None;
	if let Some(checked) = checked {
		diagnostics.extend(checked.diagnostics);
		if let Some(checked) = &checked.program {
			let lowered =
				fa_lowering::lower_after(None, checked, file, &tree.source_map, overflow_checks);
			match lowered {
				Ok(lowered) => {
					validate(&lowered.program, file, evaluating)?;
					program = Some(lowered.program);
				}
				Err(errors) => diagnostics.extend(errors),
			}
		}
	}
	if program.is_none() && !diagnostics.iter().any(Diagnostic::is_error) {
		return Err(InternalError(format!(
			"checking {file} produced neither a program nor an error"
		)));
	}
	diagnostics.sort_by_key(|diagnostic| diagnostic.span.start);
	Ok(Compilation {
		file: file.to_owned(),
		diagnostics,
		program,
		source_map: tree.source_map,
	})
}

/// The lowering promises a valid program: a broken rule is its bug.
fn validate(program: &fa_ir::Program, file: &str, evaluating: bool) -> Result<(), InternalError> {
	let validate = if evaluating {
		fa_ir::validate_for_evaluation
	} else {
		fa_ir::validate
	};
	let Err(errors) = validate(program) else {
		return Ok(());
	};
	let mut message = format!("the lowering of {file} gave an invalid program");
	for error in errors {
		let _ = write!(message, "\n  {:?}: {}", error.rule, error.message);
	}
	Err(InternalError(message))
}

impl Compilation {
	pub fn has_errors(&self) -> bool {
		self.diagnostics.iter().any(Diagnostic::is_error)
	}

	/// The diagnostics as the command line writes them.
	pub fn rendered_diagnostics(&self) -> String {
		render_diagnostics(&self.diagnostics, &self.file, &self.source_map)
	}
}

/// The text of diagnostics: one line each, then one line for each related place. A place is
/// the file, the line and the column of the start of a span, both counted from 1.
pub fn render_diagnostics(
	diagnostics: &[Diagnostic],
	file: &str,
	source_map: &SourceMap,
) -> String {
	let place = |span: SourceSpan| {
		let (file, line, column) = source_map.file_position(file, span.start);
		format!("{file}:{}:{}", line + 1, column + 1)
	};
	let mut text = String::new();
	for diagnostic in diagnostics {
		let severity = match diagnostic.severity {
			Severity::Error => "error",
			Severity::Warning => "warning",
		};
		let code = diagnostic
			.code
			.map(|code| format!("[{code}]"))
			.unwrap_or_default();
		let _ = writeln!(
			text,
			"{}: {severity}{code}: {}",
			place(diagnostic.span),
			diagnostic.message
		);
		for (span, note) in &diagnostic.related {
			let _ = writeln!(text, "  {}: {note}", place(*span));
		}
	}
	text
}

/// The JavaScript module of a program compiled for JavaScript.
pub fn javascript(program: &fa_ir::Program) -> Result<String, InternalError> {
	fa_codegen_js::generate(program, Style::Presented).map_err(|refusal| {
		InternalError(format!(
			"the JavaScript generator refused the program: {refusal}"
		))
	})
}

/// The name of a target in a configuration, on the command line and in the output folder.
pub fn target_name(target: Target) -> &'static str {
	match target {
		Target::JavaScript => "bun",
		Target::Native => "native",
	}
}

/// Writes the executable of a program compiled for the native target.
pub fn executable(
	program: &fa_ir::Program,
	optimize: bool,
	path: &Path,
) -> Result<(), NativeFailure> {
	let options = fa_codegen_native::Options {
		optimize,
		checked: false,
	};
	fa_codegen_native::Linker::default().build(program, options, path)
}

/// Runs a program on the reference interpreter and gives its exit status.
pub fn interpret(
	program: &fa_ir::Program,
	output: &mut (dyn Write + Send),
	errors: &mut (dyn Write + Send),
) -> i32 {
	fa_interpreter::run(program, output, errors)
}

/// Bun, found through `PATH`, then in `~/.bun/bin`.
pub fn bun() -> Option<PathBuf> {
	let name = format!("bun{}", env::consts::EXE_SUFFIX);
	let in_path = env::var_os("PATH")
		.map(|paths| env::split_paths(&paths).collect::<Vec<_>>())
		.unwrap_or_default();
	let installed = env::home_dir().map(|home| home.join(".bun/bin"));
	in_path
		.into_iter()
		.chain(installed)
		.map(|folder| folder.join(&name))
		.find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
	use super::finish;

	#[test]
	fn a_missing_program_needs_an_error_even_when_there_are_warnings() {
		let warning = fa_parser::Diagnostic::warning("unused", fa_parser::SourceSpan::new(4, 10));
		for diagnostics in [vec![], vec![warning]] {
			let tree = fa_parser::parse("let unused = 1");
			let checked = fa_checker::Checked {
				program: None,
				diagnostics,
			};
			let Err(error) = finish(tree, Some(checked), "input.fa", true, false) else {
				panic!("a missing program must fail the compilation");
			};
			assert!(error.to_string().contains("input.fa"));
		}
	}
}
