//! The driver of Fa chains the compiler stages for one entry and its sources.
//! `design/driver.md` specifies it.

mod configuration;
mod dependencies;
mod evaluation;
mod formatting;
mod packages;
mod project;
mod reading;
mod session;
mod settings;

pub use configuration::Configuration;
pub use formatting::format_sources;
pub use packages::{Package, packages};

pub use project::Project;
pub use session::{Session, Work};

use std::env;
use std::fmt::{self, Display, Formatter, Write as _};
use std::io::Write;
use std::path::PathBuf;
use std::slice;

use fa_checker::Checked;
use fa_codegen_js::{Host, Style};
use fa_lowering::{Lowered, lower_after};
use fa_parser::{SourceSpan, TypedSyntaxTree};

pub use fa_checker::{Target, is_test_file};
pub use fa_codegen_native::{Failure as NativeFailure, generate as llvm};
pub use fa_interpreter::{
	run_test as interpret_test, run_with_arguments as interpret_with_arguments,
};
pub use fa_ir::{Program, TestMode};
pub use fa_parser::{Diagnostic, Severity, SourceMap};

/// One entry and its loaded sources compiled for one target.
#[derive(Clone)]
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

	fn unexplained(file: &str) -> Self {
		Self(format!(
			"checking {file} produced neither a program nor an error"
		))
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
	Project::text(source, file).compile(target, overflow_checks)
}

#[derive(Clone, Copy)]
struct Options {
	overflow_checks: bool,
	/// The compiler runs the program itself.
	evaluating: bool,
}

/// One path from a checked program to executable IR, for any number of sources. The functions
/// that the check took from an earlier one come from its program. Gives nothing when only a check
/// of all the functions together can place an error.
fn finish(
	tree: TypedSyntaxTree,
	checked: Option<Checked>,
	parts: Vec<fa_checker::Program>,
	previous: Option<&Lowered>,
	file: &str,
	options: Options,
) -> Result<Option<(Compilation, Option<Lowered>)>, InternalError> {
	// Release the syntax tree before lowering allocates the IR program.
	let TypedSyntaxTree {
		mut diagnostics,
		source_map,
		..
	} = tree;
	let mut program = None;
	if let Some(checked) = checked {
		diagnostics.extend(checked.diagnostics);
		if let Some(checked) = &checked.program {
			let (previous, checks) = (previous.cloned(), options.overflow_checks);
			match lower_after(previous, parts, checked, file, &source_map, checks) {
				Ok(lowered) => program = Some(lowered),
				Err(errors) if errors.is_empty() => return Ok(None),
				Err(errors) => diagnostics.extend(errors),
			}
		}
	}
	if let Some(lowered) = &program {
		let previous = previous.map(|lowered| &lowered.program);
		validate(&lowered.program, previous, file, options.evaluating)?;
	}
	if program.is_none() && !diagnostics.iter().any(Diagnostic::is_error) {
		return Err(InternalError::unexplained(file));
	}
	diagnostics.sort_by_key(|diagnostic| diagnostic.span.start);
	let compilation = Compilation {
		file: file.to_owned(),
		diagnostics,
		program: program.as_ref().map(|lowered| lowered.program.clone()),
		source_map,
	};
	Ok(Some((compilation, program)))
}

/// The lowering promises a valid program: a broken rule is its bug.
fn validate(
	program: &Program,
	previous: Option<&Program>,
	file: &str,
	evaluating: bool,
) -> Result<(), InternalError> {
	let Err(errors) = fa_ir::validate_after(program, previous, evaluating) else {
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

	pub fn each_rendered_diagnostic(&self) -> impl Iterator<Item = String> {
		(self.diagnostics.iter())
			.map(|one| render_diagnostics(slice::from_ref(one), &self.file, &self.source_map))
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
	javascript_for(program, Host::Bun)
}

/// The script of a page that runs a program compiled for the web.
pub fn page(program: &fa_ir::Program) -> Result<String, InternalError> {
	javascript_for(program, Host::Page)
}

fn javascript_for(program: &fa_ir::Program, host: Host) -> Result<String, InternalError> {
	fa_codegen_js::generate_for(program, Style::Presented, host).map_err(|refusal| {
		InternalError(format!(
			"the JavaScript generator refused the program: {refusal}"
		))
	})
}

/// The name of a target in a configuration, on the command line and in the output folder.
pub fn target_name(target: Target) -> &'static str {
	match target {
		Target::Bun => "bun",
		Target::Web => "web",
		Target::Native => "native",
	}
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
	use super::{Options, finish};

	#[test]
	fn a_missing_program_needs_an_error_even_when_there_are_warnings() {
		let warning = fa_parser::Diagnostic::warning("unused", fa_parser::SourceSpan::new(4, 10));
		for diagnostics in [vec![], vec![warning]] {
			let tree = fa_parser::parse("let unused = 1");
			let checked = fa_checker::Checked {
				program: None,
				diagnostics,
			};
			let options = Options {
				overflow_checks: true,
				evaluating: false,
			};
			let Err(error) = finish(tree, Some(checked), Vec::new(), None, "input.fa", options)
			else {
				panic!("a missing program must fail the compilation");
			};
			assert!(error.to_string().contains("input.fa"));
		}
	}
}
