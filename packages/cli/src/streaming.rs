//! `fa check` and `fa build` of a package on the parallel and streaming
//! pipeline (`fa_analyzer::pipeline`, design/parallel-pipeline.md): the
//! units of the module graph are analyzed on every core, each module's
//! JavaScript is generated and written by the thread that analyzed it, and
//! a unit's trees, analyses and types are dropped once it is done. What is
//! kept to the end: the interfaces of the modules, and their diagnostics.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use fa_analyzer::ids::FileId;
use fa_analyzer::pipeline::{self, Report, UnitSink};
use fa_analyzer::proofs::ProofFile;
use fa_analyzer::{Diagnostic, Session, Severity};
use fa_codegen_js::{
	EntryInputs, EntryModule, EntryOptions, ModuleSink, Options, ProgramProofs, Target,
};

use crate::project::{self, Prepared, Project};
use crate::report as diagnostics;
use crate::timings;

/// The options of a run: `FA_SCHEDULE_SEED` shuffles the order of ready
/// units (the determinism tests).
fn run_options(entry: &str) -> pipeline::Options {
	pipeline::Options {
		entry: Some(entry.to_string()),
		seed: std::env::var("FA_SCHEDULE_SEED")
			.ok()
			.and_then(|seed| seed.parse().ok())
			.unwrap_or(0),
		measure: timings::enabled(),
		..pipeline::Options::default()
	}
}

/// How a module's path is shown (as `Loaded::shown` does).
fn shown(session: &Session, project: &Project, module: &str) -> String {
	let relative = session
		.resolver()
		.map_or_else(|| format!("{module}.fa"), |resolver| resolver.path(module));
	if project.shown.as_os_str().is_empty()
		|| module.starts_with(fa_analyzer::mounts::DEPENDENCY_PREFIX)
	{
		relative
	} else {
		project.shown.join(relative).display().to_string()
	}
}

/// The diagnostics of a run and of the configuration files, in the order
/// of the module paths.
fn render(
	prepared: &Prepared,
	report: &Report,
	extra: &[(String, Vec<Diagnostic>)],
) -> diagnostics::Report {
	let session = &prepared.session;
	// (module, path, text, diagnostics, whether the text is the analysed one)
	let mut files: Vec<(String, String, String, Vec<Diagnostic>, bool)> = Vec::new();
	// the configuration files, analyzed while preparing
	for file in (0..session.file_count()).map(FileId::new) {
		let module = session.module(file);
		if session.loaded_module(module) != Some(file) || session.diagnostics(file).is_empty() {
			continue;
		}
		files.push((
			module.to_string(),
			shown(session, &prepared.project, module),
			session.text(file).to_string(),
			session.diagnostics(file).to_vec(),
			true,
		));
	}
	for module in &report.modules {
		let mut diagnostics = module.diagnostics.clone();
		if let Some((_, more)) = extra.iter().find(|(other, _)| *other == module.module) {
			diagnostics.extend(more.iter().cloned());
			fa_analyzer::diagnostics::sort(&mut diagnostics);
		}
		if diagnostics.is_empty() {
			continue;
		}
		// the text analysed when it has fixes, else read again (to show lines)
		let text = module.source.clone().or_else(|| {
			session
				.resolver()
				.and_then(|resolver| resolver.source(&module.module))
		});
		files.push((
			module.module.clone(),
			shown(session, &prepared.project, &module.module),
			text.as_deref().unwrap_or_default().to_string(),
			diagnostics,
			module.source.is_some(),
		));
	}
	files.sort_by(|a, b| a.0.cmp(&b.0));
	let mut out = diagnostics::Report::default();
	for warning in &prepared.warnings {
		out.warning(warning);
	}
	for (module, path, text, diagnostics, analysed) in &files {
		let disk = analysed
			.then(|| project::editable_file(session, &prepared.project.base, module))
			.flatten();
		out.file(path, disk, text, diagnostics);
	}
	out
}

/// Prepares a package for a target; `types_of`: the session whose global
/// type store it shares (another target's run).
fn prepare(
	project: &Project,
	target: &str,
	types_of: Option<&Session>,
) -> Result<Prepared, String> {
	let mut session = match types_of {
		Some(other) => Session::sharing_types_of(other),
		None => Session::new(),
	};
	session.set_target(target);
	project::prepare_package(project.clone(), target, session)
}

/// Whether a project is checked and built on the pipeline: a package (not
/// a script of one, not a standalone file).
pub(crate) fn applies(project: &Project) -> bool {
	project.package && project.entry.is_none()
}

/// Records the sizes of a run for `--timings`.
fn record(report: &Report) {
	timings::record_pipeline(&report.stats, report.modules.len());
}

/// The diagnostics of `fa check` of a package, and whether one is an
/// error: every module analyzed for the default target, then the modules
/// that depend on the target analyzed again for each other target of the
/// configuration (bug: the whole package was analyzed again, §4 #19).
pub(crate) fn diagnose(project: Project) -> Option<(diagnostics::Report, bool)> {
	let prepared = match prepare(&project, "bun", None) {
		Ok(prepared) => prepared,
		Err(message) => {
			crate::color::eprintln_message(&message);
			return None;
		}
	};
	let mut prepared = prepared;
	let options = run_options(&prepared.entry);
	let report = timings::phase("pipeline", || {
		pipeline::analyze_package(&mut prepared.session, &options, None, &pipeline::NoSink)
	});
	record(&report);
	let mut rendered = timings::phase("render", || render(&prepared, &report, &[]));
	let mut errors = report.has_errors() || has_errors(&prepared.session);
	let dirty = report.modules.iter().any(|module| module.reads_target);
	// `--timings`: why the other targets are analyzed
	if timings::enabled() {
		let readers: Vec<&str> = report
			.modules
			.iter()
			.filter(|module| module.reads_target)
			.map(|module| module.module.as_str())
			.collect();
		if let Some(first) = readers.first() {
			eprintln!(
				"timings: {} modules read the target (first: {first})",
				readers.len()
			);
		}
	}
	if dirty {
		let targets = prepared.configuration.as_ref().map_or_else(
			|| vec!["web".to_string(), "bun".to_string(), "native".to_string()],
			|configuration| configuration.targets.clone(),
		);
		for target in targets.iter().filter(|target| *target != "bun") {
			let mut other = match prepare(&project, target, Some(&prepared.session)) {
				Ok(other) => other,
				Err(message) => {
					crate::report_target_error(&message, target);
					errors = true;
					continue;
				}
			};
			let options = pipeline::Options {
				retarget: true,
				..run_options(&other.entry)
			};
			let again = timings::phase("pipeline", || {
				pipeline::analyze_package(
					&mut other.session,
					&options,
					Some(&report),
					&pipeline::NoSink,
				)
			});
			record(&again);
			errors |= again.has_errors();
			rendered.merge_target(render(&other, &again, &[]), target);
		}
	}
	Some((rendered, errors))
}

/// Whether the configuration files have an error.
fn has_errors(session: &Session) -> bool {
	(0..session.file_count()).map(FileId::new).any(|file| {
		session
			.diagnostics(file)
			.iter()
			.any(|diagnostic| diagnostic.severity == Severity::Error)
	})
}

/// Generates the JavaScript of each unit as it is analyzed.
struct BuildSink<'a> {
	options: Options,
	/// The tests are run (`fa test`): the test files are generated with
	/// their tests.
	tests: bool,
	/// A test file has a `test only`.
	focused: AtomicBool,
	sink: &'a project::DirectorySink,
	/// A unit had an error: the next ones aren't generated.
	failed: AtomicBool,
	/// The modules written: `(module, helpers, has $main)`.
	written: Mutex<Vec<Written>>,
	/// The errors of the backend, by module.
	errors: Mutex<Vec<(String, Vec<Diagnostic>)>>,
	/// The first error writing a module.
	io_error: Mutex<Option<std::io::Error>>,
	/// The claims of the proofs of the units analyzed so far
	/// (`fa_analyzer::proofs::unit_claims`), resolved after the last one.
	claims: Mutex<BTreeSet<String>>,
	/// The units with files whose code depends on the program's claims
	/// (`fa_codegen_js::reads_program_claims`): generated once every
	/// unit is analyzed, from a re-analysis ([`BuildSink::generate_deferred`]).
	deferred: Mutex<Vec<Deferred>>,
	/// `FA_DEFER_UNITS=1` (tests): every unit is generated in the second
	/// pass, which must write the same modules as the first.
	defer_all: bool,
	/// Resolved once after all units, shared by key-loop specializations
	/// and the remaining modules deferred for their proofs.
	resolved_options: std::sync::OnceLock<Options>,
}

/// A unit generated after the last one ([`BuildSink::deferred`]).
struct Deferred {
	/// Its modules, analyzed again together.
	unit: Vec<String>,
	/// The modules generated then (the others are written already).
	generated: Vec<String>,
}

impl UnitSink for BuildSink<'_> {
	fn specialized(&self, session: &Session, files: &[FileId]) {
		if files.iter().any(|&file| {
			session
				.diagnostics(file)
				.iter()
				.any(|diagnostic| diagnostic.severity == Severity::Error)
		}) {
			self.failed.store(true, Ordering::Relaxed);
			return;
		}
		if self.failed.load(Ordering::Relaxed) {
			return;
		}
		let generated = {
			let mut deferred = lock(&self.deferred);
			let generated: Vec<_> = files
				.iter()
				.copied()
				.filter(|&file| {
					deferred.iter().any(|unit| {
						unit.generated
							.iter()
							.any(|module| module == session.module(file))
					})
				})
				.collect();
			for unit in &mut *deferred {
				unit.generated
					.retain(|module| !generated.iter().any(|&file| module == session.module(file)));
			}
			deferred.retain(|unit| !unit.generated.is_empty());
			generated
		};
		for file in generated {
			self.generate(session, file, self.resolved_options());
		}
	}

	fn unit(&self, session: &mut Session, files: &[FileId]) {
		let erroneous = files.iter().any(|&file| {
			session
				.diagnostics(file)
				.iter()
				.any(|diagnostic| diagnostic.severity == Severity::Error)
		});
		if erroneous {
			self.failed.store(true, Ordering::Relaxed);
		}
		if self.tests {
			let focused = files.iter().any(|&file| {
				session.role(file) == fa_analyzer::FileRole::Test && {
					let tree = session.tree(file);
					(0..tree.nodes.len()).any(|index| {
						matches!(
							fa_analyzer::syntax::view(tree, fa_analyzer::ids::NodeId::new(index)),
							fa_analyzer::syntax::View::Test {
								modifier: Some(fa_analyzer::syntax::TestModifier::Only),
								..
							}
						)
					})
				}
			});
			if focused {
				self.focused.store(true, Ordering::Relaxed);
			}
		}
		if self.failed.load(Ordering::Relaxed) {
			return;
		}
		// the unit's part of the program's proofs (design/decisions.md,
		// "JavaScript package builds use the program's proofs like native
		// per-unit builds")
		let session: &Session = session;
		let types = session.types();
		let claims = {
			let proof_files: Vec<ProofFile<'_>> = files
				.iter()
				.map(|&file| {
					ProofFile::new(session.tree(file), session.analysis(file), types)
						.with_module(session.module(file))
				})
				.collect();
			fa_analyzer::proofs::unit_claims_of_goal(&proof_files, self.options.overflow_checks)
		};
		lock(&self.claims).extend(claims);
		let mut generated = Vec::new();
		for &file in files {
			if self.defer_all
				|| !session
					.source_file(file)
					.interface
					.key_loop_params
					.is_empty()
				|| fa_codegen_js::reads_program_claims(session, file, self.options.overflow_checks)
			{
				generated.push(session.module(file).to_string());
			} else {
				self.generate(session, file, &self.options);
			}
		}
		if !generated.is_empty() {
			lock(&self.deferred).push(Deferred {
				unit: files
					.iter()
					.map(|&file| session.module(file).to_string())
					.collect(),
				generated,
			});
		}
	}
}

/// Locks a mutex, even poisoned.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
	mutex
		.lock()
		.unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl BuildSink<'_> {
	fn resolved_options(&self) -> &Options {
		self.resolved_options.get_or_init(|| {
			let claims = std::mem::take(&mut *lock(&self.claims));
			let failed = fa_analyzer::proofs::resolve_claims_owned(claims);
			Options {
				proofs: ProgramProofs::Claims(std::sync::Arc::new(failed)),
				..self.options.clone()
			}
		})
	}
	/// Generates and writes the module of a file.
	fn generate(&self, session: &Session, file: FileId, options: &Options) {
		let module = session.module(file).to_string();
		match fa_codegen_js::generate_unit_module(session, file, options, self.tests, self.sink) {
			Ok(Ok(written)) => lock(&self.written).push((
				module,
				written.helpers,
				written.has_main,
				written.asynchronous,
			)),
			Ok(Err(diagnostics)) => {
				self.failed.store(true, Ordering::Relaxed);
				lock(&self.errors).push((module, diagnostics));
			}
			Err(error) => {
				self.failed.store(true, Ordering::Relaxed);
				lock(&self.io_error).get_or_insert(error);
			}
		}
	}

	/// The second pass of a build, once every unit is analyzed: the
	/// program's claims resolved, the deferred units analyzed again against
	/// the published interfaces (`pipeline::Report::reanalyzer`, as the
	/// native builds per unit), in parallel, and their files generated with
	/// the claims. Each re-analysis is dropped once its files are written:
	/// the memory stays that of the units in flight.
	fn generate_deferred(&self, root: &mut Session, report: &Report) {
		let deferred = std::mem::take(&mut *lock(&self.deferred));
		if deferred.is_empty() || self.failed.load(Ordering::Relaxed) || report.has_errors() {
			return;
		}
		let options = self.resolved_options();
		let reanalyzer = report.reanalyzer(root);
		let generate = |unit: &Deferred| {
			if self.failed.load(Ordering::Relaxed) {
				return;
			}
			let paths: Vec<&str> = unit.unit.iter().map(String::as_str).collect();
			let (session, files) = reanalyzer.analyze(&paths);
			for &file in &files {
				if unit
					.generated
					.iter()
					.any(|module| module == session.module(file))
				{
					self.generate(&session, file, options);
				}
			}
		};
		let generate = &generate;
		fa_analyzer::parallel::pool().scope(|scope| {
			for unit in &deferred {
				scope.spawn(move |_| generate(unit));
			}
		});
	}
}

/// The outcome of [`build`]: the modules written, or the exit code.
pub(crate) enum Built {
	/// The paths of the modules written, `main.js` first.
	Written(Vec<PathBuf>),
	/// Stopped (an error, no test to run): the messages are printed.
	Failed(i32),
}

/// What [`build`] builds the package for.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Purpose {
	/// `fa test`: the test files and a `main.js` running their tests.
	pub tests: bool,
	/// `fa run`, `fa test`: the warnings are printed only with an error.
	pub quiet: bool,
	/// The output folder is replaced as a whole (the cache of `fa run`),
	/// not merged into.
	pub replace: bool,
}

impl Purpose {
	/// The command, in messages: `fa test`, `fa run` (the cache replaced
	/// as a whole), else `fa build`.
	fn command(&self) -> &'static str {
		match (self.tests, self.replace) {
			(true, _) => "fa test",
			(false, true) => "fa run",
			(false, false) => "fa build",
		}
	}
}

/// `fa build` of a package for a JavaScript target into `directory`: the
/// modules are written into `<directory>.partial/` by the threads that
/// analyzed them, then moved into the directory (deleted on an error).
pub(crate) fn build(
	project: Project,
	target: Target,
	options: &Options,
	purpose: Purpose,
	directory_of: impl FnOnce(&Prepared) -> PathBuf,
) -> Built {
	let mut prepared = match prepare(&project, target.name(), None) {
		Ok(prepared) => prepared,
		Err(message) => {
			crate::color::eprintln_message(&message);
			return Built::Failed(1);
		}
	};
	let directory = directory_of(&prepared);
	let Some(partial) = partial_directory(&directory, purpose.command()) else {
		return Built::Failed(1);
	};
	let directory_sink = project::DirectorySink::new(&partial);
	let mut options = options.clone();
	options.path = prepared.project.shown.display().to_string();
	if options.libraries.is_empty() {
		options.libraries =
			crate::c_libraries(prepared.configuration.as_ref(), &prepared.project.base);
	}
	let sink = BuildSink::new(options.clone(), purpose.tests, &directory_sink);
	let run = run_options(&prepared.entry);
	let report = timings::phase("pipeline", || {
		pipeline::analyze_package(&mut prepared.session, &run, None, &sink)
	});
	record(&report);
	timings::phase("proofs", || {
		sink.generate_deferred(&mut prepared.session, &report)
	});
	let focused = sink.focused.load(Ordering::Relaxed);
	let written = match sink.finish(&prepared, &report, purpose, &directory) {
		Some(written) => written,
		None => {
			let _ = fs::remove_dir_all(&partial);
			return Built::Failed(1);
		}
	};
	if purpose.tests
		&& let Some(code) = tests_stop(&prepared, &report, focused)
	{
		let _ = fs::remove_dir_all(&partial);
		return Built::Failed(code);
	}
	let paths = module_paths(&report, &written, purpose, options.declarations);
	let entry = Entry {
		report: &report,
		session: &prepared.session,
		written: &written,
		options: &options,
		tests: purpose.tests,
	};
	let result = write_entry(&entry, &directory_sink)
		.and_then(|()| finish_directory(&partial, &directory, &paths, target, purpose.replace));
	if let Err(error) = result {
		let _ = fs::remove_dir_all(&partial);
		eprintln!(
			"{}: can't write into `{}`: {error}",
			purpose.command(),
			directory.display()
		);
		return Built::Failed(1);
	}
	Built::Written(paths.iter().map(|path| directory.join(path)).collect())
}

/// The folder the modules of a build are written into before they are
/// moved into `directory`: one per process, so that two runs of the same
/// package don't share it; `None` (the error printed) when it can't be made.
fn partial_directory(directory: &Path, command: &str) -> Option<PathBuf> {
	let mut partial = directory.as_os_str().to_owned();
	partial.push(format!(".{}.partial", std::process::id()));
	let partial = PathBuf::from(partial);
	let _ = fs::remove_dir_all(&partial);
	if let Err(error) = fs::create_dir_all(&partial) {
		eprintln!(
			"{command}: can't write into `{}`: {error}",
			partial.display()
		);
		return None;
	}
	Some(partial)
}

/// A module written: (module, the helpers it uses, whether it has `$main`).
/// A module written: its path, its helpers, whether it has `$main`, and
/// whether it was generated in asynchronous mode.
type Written = (String, Vec<&'static str>, bool, bool);

impl<'a> BuildSink<'a> {
	fn new(options: Options, tests: bool, sink: &'a project::DirectorySink) -> Self {
		BuildSink {
			options,
			tests,
			focused: AtomicBool::new(false),
			sink,
			failed: AtomicBool::new(false),
			written: Mutex::new(Vec::new()),
			errors: Mutex::new(Vec::new()),
			io_error: Mutex::new(None),
			claims: Mutex::new(BTreeSet::new()),
			deferred: Mutex::new(Vec::new()),
			defer_all: std::env::var_os("FA_DEFER_UNITS").is_some_and(|value| value == "1"),
			resolved_options: std::sync::OnceLock::new(),
		}
	}

	/// The end of the analysis: prints the diagnostics (with the backend's
	/// errors; only on an error for a quiet purpose), and gives the modules
	/// written, sorted, or `None` on an error.
	fn finish(
		self,
		prepared: &Prepared,
		report: &Report,
		purpose: Purpose,
		directory: &Path,
	) -> Option<Vec<Written>> {
		let backend: Vec<(String, Vec<Diagnostic>)> = self
			.errors
			.into_inner()
			.unwrap_or_else(|poisoned| poisoned.into_inner());
		let rendered = timings::phase("render", || render(prepared, report, &backend).text());
		let failed = report.has_errors() || has_errors(&prepared.session) || !backend.is_empty();
		if !purpose.quiet || failed {
			crate::color::eprint_diagnostics(&rendered);
		}
		let io_error = self
			.io_error
			.into_inner()
			.unwrap_or_else(|poisoned| poisoned.into_inner());
		if let Some(error) = &io_error {
			eprintln!(
				"{}: can't write into `{}`: {error}",
				purpose.command(),
				directory.display()
			);
		}
		if failed || io_error.is_some() {
			return None;
		}
		let mut written = self
			.written
			.into_inner()
			.unwrap_or_else(|poisoned| poisoned.into_inner());
		written.sort_by(|a, b| a.0.cmp(&b.0));
		Some(written)
	}
}

/// `fa test`: the exit code when the tests don't run (no test file, or a
/// `test only` where it is forbidden, `TEST004`).
fn tests_stop(prepared: &Prepared, report: &Report, focused: bool) -> Option<i32> {
	if report.tests.is_empty() {
		eprintln!("fa test: no test file (`*.test.fa`) in this package");
		return Some(0);
	}
	if focused && let Some(reason) = project::focus_forbidden(&prepared.project.base) {
		eprintln!(
			"error[TEST004]: a `test only` would hide the other tests, and {reason}: remove `only`"
		);
		return Some(1);
	}
	None
}

/// The paths of the modules of the output, `main.js` first: the entry
/// module, the runtime, and the modules written (the test files only for
/// the tests).
fn module_paths(
	report: &Report,
	written: &[Written],
	purpose: Purpose,
	declarations: bool,
) -> Vec<String> {
	let mut paths = vec!["main.js".to_string(), "$runtime.js".to_string()];
	for (module, _, _, _) in written.iter().filter(|(module, _, _, _)| {
		report
			.module(module)
			.is_some_and(|module| purpose.tests || module.role != fa_analyzer::FileRole::Test)
	}) {
		let path = fa_codegen_js::js_path(module);
		// `--declarations`: its `.d.ts` next to it
		if declarations {
			paths.push(fa_codegen_js::declarations_path(&path));
		}
		paths.push(path);
	}
	if declarations {
		paths.push("main.d.ts".to_string());
	}
	// the thread of a worker (`fa_codegen_js::worker_module`)
	if written
		.iter()
		.any(|(_, used, _, _)| used.contains(&"FaWorker"))
	{
		paths.push(fa_codegen_js::WORKER_MODULE.to_string());
	}
	paths
}

/// What the entry module (`main.js`) and the runtime are made from.
struct Entry<'e> {
	report: &'e Report,
	session: &'e Session,
	written: &'e [Written],
	options: &'e Options,
	tests: bool,
}

/// Writes `main.js` (the initialization order, the entry, the tests) and
/// `$runtime.js` (the helpers the modules use).
fn write_entry(entry: &Entry, sink: &project::DirectorySink) -> std::io::Result<()> {
	let Entry {
		report,
		session,
		written,
		options,
		tests,
	} = *entry;
	let mut helpers: BTreeSet<&'static str> = BTreeSet::new();
	for (_, used, _, _) in written {
		helpers.extend(used.iter().copied());
	}
	let entry_module = report.entry.as_ref().map(|module| EntryModule {
		module: module.clone(),
		has_main: written
			.iter()
			.any(|(other, _, has_main, _)| other == module && *has_main),
		export: report.entry_export(session, module),
		asynchronous: written
			.iter()
			.any(|(other, _, _, asynchronous)| other == module && *asynchronous),
	});
	let inputs = EntryInputs {
		init_order: report.init_order.clone(),
		entry: entry_module,
		tests: if tests {
			report.tests.clone()
		} else {
			Vec::new()
		},
	};
	let main = fa_codegen_js::entry_module(&inputs, options, &EntryOptions { tests }, &mut helpers);
	// the thread of a worker (J2)
	if let Some(worker) = fa_codegen_js::worker_module(&inputs, &mut helpers) {
		sink.write(fa_codegen_js::WORKER_MODULE, &worker)?;
	}
	let runtime = fa_codegen_js::runtime_module(&helpers);
	sink.write("$runtime.js", &runtime)?;
	if options.declarations {
		sink.write("main.d.ts", fa_codegen_js::ENTRY_DECLARATIONS)?;
	}
	sink.write("main.js", &main)
}

/// Moves the modules written into `partial` into `directory` (replacing it
/// as a whole with `replace`), with a `package.json` declaring ES modules
/// for Node.
fn finish_directory(
	partial: &Path,
	directory: &Path,
	paths: &[String],
	target: Target,
	replace: bool,
) -> std::io::Result<()> {
	if target == Target::Node {
		fs::write(partial.join("package.json"), "{ \"type\": \"module\" }\n")?;
	}
	timings::phase("write", || {
		if replace {
			let _ = fs::remove_dir_all(directory);
			if let Some(parent) = directory.parent() {
				fs::create_dir_all(parent)?;
			}
			return fs::rename(partial, directory);
		}
		project::move_into(partial, directory, paths)?;
		if target == Target::Node {
			fs::rename(partial.join("package.json"), directory.join("package.json"))?;
		}
		fs::remove_dir_all(partial)
	})
}

/// Whether a path is a package folder checked on the pipeline.
pub(crate) fn locate(path: Option<&Path>) -> Option<Project> {
	let project = project::locate(path).ok()?;
	applies(&project).then_some(project)
}

/// The outcome of [`build_native`].
pub(crate) enum NativeBuilt {
	/// The program, linked.
	Built(fa_codegen_llvm::Artifact),
	/// The program, loaded in this process by the JIT (`fa run`).
	Loaded(Box<dyn fa_codegen_llvm::LoadedProgram>),
	/// Errors: the messages to print.
	Failed(String),
	/// The program can't be compiled per unit (an asynchronous program, a
	/// construct the units don't compile yet): the reason, to compile it as
	/// one module instead.
	Fallback(String),
}

/// `fa build` (release: ThinLTO) or `fa run` (`development`: plain objects,
/// cached) of a package for an LLVM target, on the pipeline
/// (design/parallel-pipeline.md §3.3): each unit is compiled into an object
/// by the thread that analyzed it, then the program is linked. `output`:
/// the folder of the executable, else the package's `<build.output>/<target>/`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_native(
	backend: &dyn crate::native::Backend,
	project: Project,
	target: fa_codegen_llvm::Target,
	options: &fa_codegen_llvm::Options,
	development: bool,
	output: Option<&Path>,
	verbose: bool,
	jit: bool,
) -> NativeBuilt {
	let mut prepared = match prepare(&project, target.analysis_target(), None) {
		Ok(prepared) => prepared,
		Err(message) => return NativeBuilt::Failed(message),
	};
	let directory = match output {
		Some(output) => output.to_path_buf(),
		None => {
			let folder = prepared.configuration.as_ref().map_or_else(
				|| "build".to_string(),
				|configuration| configuration.build.output.clone(),
			);
			prepared.project.base.join(folder).join(target.name())
		}
	};
	let objects = {
		let mut name = directory.as_os_str().to_owned();
		name.push(format!(".{}.objects", std::process::id()));
		PathBuf::from(name)
	};
	let cache = crate::dependencies::cache_root().join("native");
	let split = fa_codegen_llvm::SplitOptions {
		lto: !development && options.optimized(),
		// `FA_LTO=full`: units written for full LTO from the start
		full_lto: !development && std::env::var("FA_LTO").is_ok_and(|value| value == "full"),
		verbose,
		cache: development.then(|| cache.join("objects")),
		runtime_cache: Some(cache.join("runtime")),
		jobs: 0,
		// merged from the units by `compile_package`
		facts: None,
		// set by `compile_package` from the libraries
		c_library: None,
		// set below, once the libraries are known
		in_memory: false,
		cache_version: None,
	};
	// a C library (`build.cLibrary`, `fa build` only): the API file is the entry
	let configuration = prepared.configuration.as_ref().filter(|_| !development);
	let c_library = match crate::build::c_library_of(configuration, &prepared.project.base) {
		Ok(c_library) => c_library,
		Err(message) => return NativeBuilt::Failed(message),
	};
	let entry = c_library
		.as_ref()
		.map_or_else(|| prepared.entry.clone(), |library| library.api_module());
	let libraries = fa_codegen_llvm::Libraries {
		c_library,
		link: prepared
			.configuration
			.as_ref()
			.map(|configuration| configuration.build.link.clone())
			.unwrap_or_default(),
		paths: prepared
			.configuration
			.as_ref()
			.map(|configuration| {
				configuration
					.build
					.library_paths
					.iter()
					.map(|path| prepared.project.base.join(path))
					.collect()
			})
			.unwrap_or_default(),
	};
	// `fa run`: loaded in this process by the JIT, without a link
	let split = fa_codegen_llvm::SplitOptions {
		in_memory: jit && fa_codegen_llvm::jit_available(target, options, &libraries),
		..split
	};
	let run = run_options(&entry);
	let (report, outcome) = timings::phase("pipeline", || {
		backend.compile_package(
			&mut prepared.session,
			&run,
			target,
			options,
			&split,
			&objects,
			&directory.join("main"),
			&libraries,
		)
	});
	record(&report);
	let rendered = timings::phase("render", || render(&prepared, &report, &[]).text());
	if report.has_errors() || has_errors(&prepared.session) {
		return NativeBuilt::Failed(rendered);
	}
	match outcome {
		fa_codegen_llvm::PackageOutcome::Built(artifact) => {
			crate::color::eprint_diagnostics(&rendered);
			NativeBuilt::Built(artifact)
		}
		fa_codegen_llvm::PackageOutcome::Loaded(program) => {
			crate::color::eprint_diagnostics(&rendered);
			NativeBuilt::Loaded(program)
		}
		fa_codegen_llvm::PackageOutcome::Errors => NativeBuilt::Failed(rendered),
		fa_codegen_llvm::PackageOutcome::Unsupported(reason) => NativeBuilt::Fallback(reason),
		fa_codegen_llvm::PackageOutcome::Failed(error) => {
			NativeBuilt::Failed(format!("{rendered}{error}\n"))
		}
	}
}
