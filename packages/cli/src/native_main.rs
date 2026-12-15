//! The `fa-native` binary: the `fa` command with the LLVM backend
//! (`fa-codegen-llvm`) registered, run by `fa build` and `fa run` for the
//! `native`, `native-freestanding` and `wasm` targets (`src/native.rs`).
//! It is the only binary that links `libLLVM`.

use std::ffi::OsString;
use std::path::Path;

use fa::native::{Backend, Input, PackageOptions};
use fa_analyzer::Session;
use fa_analyzer::ids::{FileId, NodeId};
use fa_analyzer::modules::Program;
use fa_native_api::PackageOutcome;

/// Counts the heap in use, like `fa` (`fa_interpreter::memory`).
#[global_allocator]
static ALLOCATOR: fa_interpreter::memory::CountingAllocator<mimalloc::MiMalloc> =
	fa_interpreter::memory::CountingAllocator(mimalloc::MiMalloc);

/// The LLVM backend.
struct Llvm;

impl Backend for Llvm {
	fn llvm_available(&self) -> bool {
		fa_codegen_llvm::llvm_available()
	}

	fn jit_available(
		&self,
		target: fa_codegen_llvm::Target,
		options: &fa_codegen_llvm::Options,
		libraries: &fa_codegen_llvm::Libraries,
	) -> bool {
		fa_codegen_llvm::jit_available(target, options, libraries)
	}

	fn javascript_runtime(&self) -> Result<OsString, String> {
		fa_codegen_llvm::javascript_runtime().map_err(|error| error.to_string())
	}

	fn program_tests(&self, session: &Session, program: &Program) -> Vec<(FileId, NodeId)> {
		fa_codegen_llvm::program_tests(session, program)
	}

	fn compile(
		&self,
		session: &Session,
		input: Input<'_>,
		target: fa_codegen_llvm::Target,
		options: &fa_codegen_llvm::Options,
		output: &Path,
		libraries: &fa_codegen_llvm::Libraries,
	) -> Result<fa_codegen_llvm::Artifact, String> {
		let compiled = match input {
			Input::File { file, shown } => fa_codegen_llvm::compile_linking(
				session, file, shown, target, options, output, libraries,
			),
			Input::Program(program) => fa_codegen_llvm::compile_program_linking(
				session, program, target, options, output, libraries,
			),
			Input::Tests(program) => fa_codegen_llvm::compile_tests_linking(
				session, program, target, options, output, libraries,
			),
		};
		compiled.map_err(|error| format!("{error}\n"))
	}

	fn load(
		&self,
		session: &Session,
		input: Input<'_>,
		options: &fa_codegen_llvm::Options,
	) -> Result<Option<Box<dyn fa_codegen_llvm::LoadedProgram>>, String> {
		let source = match input {
			Input::File { file, shown } => fa_codegen_llvm::Source::File { file, path: shown },
			Input::Program(program) => fa_codegen_llvm::Source::Program(program),
			Input::Tests(program) => fa_codegen_llvm::Source::Tests(program),
		};
		match fa_codegen_llvm::load(session, source, options) {
			Ok(program) => Ok(Some(program)),
			// the caller links it (`FA_JIT_TRACE=1` says why)
			Err(fa_codegen_llvm::Error::Jit(_)) => Ok(None),
			Err(error) => Err(format!("{error}\n")),
		}
	}

	fn compile_package(
		&self,
		root: &mut Session,
		run: &fa_analyzer::pipeline::Options,
		target: fa_codegen_llvm::Target,
		options: &fa_codegen_llvm::Options,
		package: PackageOptions,
		objects: &Path,
		output: &Path,
		libraries: &fa_codegen_llvm::Libraries,
	) -> (fa_analyzer::pipeline::Report, PackageOutcome<String>) {
		let PackageOptions {
			cache,
			development,
			verbose,
			jit,
		} = package;
		let split = fa_codegen_llvm::SplitOptions {
			lto: !development && options.optimized(),
			full_lto: !development && std::env::var("FA_LTO").is_ok_and(|value| value == "full"),
			verbose,
			cache: development.then(|| cache.join("objects")),
			runtime_cache: Some(cache.join("runtime")),
			in_memory: jit && self.jit_available(target, options, libraries),
			..Default::default()
		};
		let (report, outcome) = fa_codegen_llvm::compile_package(
			root, run, target, options, &split, objects, output, libraries,
		);
		let outcome = match outcome {
			PackageOutcome::Built(artifact) => PackageOutcome::Built(artifact),
			PackageOutcome::Loaded(program) => PackageOutcome::Loaded(program),
			PackageOutcome::Errors => PackageOutcome::Errors,
			PackageOutcome::Unsupported(reason) => PackageOutcome::Unsupported(reason),
			PackageOutcome::Failed(error) => PackageOutcome::Failed(error.to_string()),
		};
		(report, outcome)
	}
}

fn main() {
	let arguments = std::env::args_os().skip(1).collect();
	let code = fa::native::main_with_backend(arguments, &Llvm);
	std::process::exit(code);
}
