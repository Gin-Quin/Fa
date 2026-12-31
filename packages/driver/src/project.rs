//! Collect the sources visible from a program. The codebase owns folder
//! lookup, the parser owns locations and the checker owns name resolution.

use std::borrow::Cow;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fa_checker::{
	Answers, Checked, Read, Recheck, check_after, check_in_parts, exported_component, identity,
	named_files,
};
use fa_codebase_parser::{Codebase, DERIVED, FileKind, Layout, Root, SourceFile};
use fa_parser::{ParsedFiles, parse};

use crate::session::{Answer, Key, Known};
use crate::settings::{self, Settings};
use crate::{
	Compilation, InternalError, Options, Session, Target, Work, evaluation, finish, reading,
};

pub struct Project {
	codebase: Codebase,
	entry: usize,
	paths: Vec<PathBuf>,
	sources: BTreeMap<usize, String>,
	/// Those of each package, for the code that reads them.
	settings: Vec<Settings>,
	/// The libraries of C that the packages name.
	libraries: fa_ir::Libraries,
}

impl Project {
	/// Index the possible neighbors and load the standalone entry.
	pub fn standalone(path: &Path) -> io::Result<Self> {
		let (codebase, entry) = Codebase::scan_standalone(path)?;
		let directory = path.parent().unwrap_or(Path::new(""));
		Self::load(directory, codebase, entry)
	}

	/// The target of an entry without a configuration: a page for one that starts with a component.
	pub fn target_alone(&self) -> Target {
		let tree = parse(&self.sources[&self.entry]);
		match exported_component(&tree, tree.root) {
			Some(_) => Target::Web,
			None => Target::Bun,
		}
	}

	pub(crate) fn load(directory: &Path, codebase: Codebase, entry: usize) -> io::Result<Self> {
		let settings = vec![Settings::default()];
		Self::load_from(codebase, entry, settings, |file| directory.join(&file.path))
	}

	pub(crate) fn load_from(
		codebase: Codebase,
		entry: usize,
		settings: Vec<Settings>,
		resolve: impl Fn(&SourceFile) -> PathBuf,
	) -> io::Result<Self> {
		let mut paths = Vec::new();
		let mut sources = BTreeMap::new();
		for (index, file) in codebase.files.iter().enumerate() {
			let path = resolve(file);
			// A standalone neighbor or another script can be an unrelated
			// program. Only a resolved name can bring it into this entry.
			let is_member =
				file.package == 0 && !matches!(file.kind, FileKind::Test | FileKind::Platform);
			if index == entry
				|| (is_member && !matches!(file.root, Root::Standalone | Root::Scripts))
			{
				sources.insert(index, fs::read_to_string(&path)?);
			}
			paths.push(path);
		}
		Ok(Self::with_standard(
			codebase, entry, paths, sources, settings,
		))
	}

	/// A program of one text, which sees no other file than those of the standard library.
	pub(crate) fn text(source: &str, path: &str) -> Self {
		let name = Path::new(path).file_name().and_then(|name| name.to_str());
		let name = name.filter(|name| name.ends_with(".fa") && !name.starts_with('.'));
		let name = name.unwrap_or("main.fa");
		let codebase = Codebase::from_paths(Layout::Standalone, [name], Some(name));
		let sources = BTreeMap::from([(0, source.to_owned())]);
		let settings = vec![Settings::default()];
		Self::with_standard(codebase, 0, vec![path.into()], sources, settings)
	}

	fn with_standard(
		codebase: Codebase,
		entry: usize,
		mut paths: Vec<PathBuf>,
		sources: BTreeMap<usize, String>,
		settings: Vec<Settings>,
	) -> Self {
		// The configuration itself has none.
		let generated = match settings.len() {
			0 => Vec::new(),
			packages => settings::paths(packages),
		};
		let files = fa_std::FILES.iter().map(|&(path, _)| path);
		let files = files
			.chain([DERIVED])
			.chain(generated.iter().map(String::as_str));
		let codebase = codebase.with_standard(files);
		let standard = codebase.files[paths.len()..].iter();
		paths.extend(standard.map(|file| Path::new("std").join(&file.path)));
		Self {
			codebase,
			entry,
			paths,
			sources,
			settings,
			libraries: fa_ir::Libraries::default(),
		}
	}

	/// The program with these libraries of C.
	pub(crate) fn linking(mut self, libraries: fa_ir::Libraries) -> Self {
		self.libraries = libraries;
		self
	}

	fn read(&self, read: &Read) -> fa_checker::Answer {
		let (source, file) = (&self.paths[read.file], &self.codebase.files[read.file]);
		// A configuration names the folder of the workspace otherwise.
		let depth = match file.root {
			Root::Workspace => 1,
			_ => file.path.split('/').count(),
		};
		let root = source.ancestors().nth(depth);
		reading::read(source, root.unwrap_or(Path::new("")), read)
	}

	pub fn compile(
		&self,
		target: Target,
		overflow_checks: bool,
	) -> Result<Compilation, InternalError> {
		self.compile_in(&mut Session::default(), target, overflow_checks)
	}

	/// Compiles with what the session knows of an earlier revision of the sources.
	pub fn compile_in(
		&self,
		session: &mut Session,
		target: Target,
		overflow_checks: bool,
	) -> Result<Compilation, InternalError> {
		let key = Key {
			entry: &self.paths[self.entry],
			target,
			overflow_checks,
		};
		session.work = Work::default();
		let mut texts = Texts::new(self, target, overflow_checks);
		if let Some(answer) = session.answer(key)
			&& (answer.files.iter())
				.all(|&file| file < self.paths.len() && texts.read(file).is_ok())
			&& texts.identity(answer.files.iter().copied()) == answer.inputs
			&& (answer.reads.iter()).all(|(read, known)| self.read(read) == *known)
		{
			return Ok(answer.compilation.clone());
		}
		let mut known = session.known(key);
		// The place of an error can be in a function that this check does not read.
		let mut is_shared = true;
		let file = self.paths[self.entry].to_string_lossy();
		let options = Options {
			overflow_checks,
			evaluating: matches!(
				self.codebase.files[self.entry].kind,
				FileKind::Configuration(_)
			),
		};
		// Codebase indices stay fixed. A newly requested module can precede
		// the entry, so map the entry back to its source position each time.
		let mut loaded: BTreeSet<_> = self.sources.keys().copied().collect();
		match texts.load_named(&mut loaded) {
			Ok(parsed) => session.work.parsed += parsed,
			Err(unreadable) => return Ok(*unreadable),
		}
		// What the compiler computed for the check, which starts again with it.
		let mut answers = Arc::new(Answers::new());
		let mut reads = Vec::new();
		// The files of the last check, when this one reads the same texts.
		let mut parsed = None;
		loop {
			let files = match parsed.take() {
				Some(files) => files,
				None => match texts.parse(&loaded) {
					Ok(files) => {
						session.work.parsed += loaded.len();
						files
					}
					Err(unreadable) => return Ok(*unreadable),
				},
			};
			let mut memory = None;
			let mut parts = Vec::new();
			let checked = if files.tree.has_errors() {
				None
			} else {
				let previous = known.as_ref().map(|known| &known.memory);
				let order: Vec<_> = loaded.iter().copied().collect();
				let entry = order.binary_search(&self.entry).expect("entry is loaded");
				let codebase = &self.codebase;
				let recheck = if is_shared {
					check_after(previous, &files, codebase, &order, entry, target, &answers)
				} else {
					check_in_parts(None, &files, codebase, &order, entry, target, 1, &answers)
				};
				match recheck {
					Ok(Recheck {
						asked: Some(asked), ..
					}) => {
						let computed = Arc::make_mut(&mut answers);
						let found = asked.reads.into_iter();
						let is_same = asked.functions.is_empty();
						texts.derive(asked.functions, &mut loaded);
						for (key, read) in found {
							let found = self.read(&read);
							computed.insert(key, found.clone());
							reads.push((read, found));
						}
						let map = &files.tree.source_map;
						let errors = match &asked.program {
							Some(program) => {
								evaluation::answer(program, &asked.questions, &file, map, computed)?
							}
							None => Vec::new(),
						};
						if errors.is_empty() {
							parsed = is_same.then_some(files);
							continue;
						}
						Some(Checked {
							program: None,
							diagnostics: errors,
						})
					}
					Ok(recheck) => {
						let read = recheck.read.iter().map(|&index| self.paths[index].clone());
						session.work.checked = read.collect();
						memory = recheck.memory;
						parts = recheck.parts;
						Some(recheck.checked)
					}
					Err(requested) => {
						loaded.extend(requested);
						continue;
					}
				}
			};
			let program = checked
				.as_ref()
				.and_then(|checked| checked.program.as_ref());
			let functions = (program.into_iter().chain(&parts)).flat_map(|p| &p.functions);
			session.work.lowered = functions.filter(|function| !function.is_reused).count();
			let previous = known.as_ref().map(|known| &known.lowered);
			let finished = finish(files.tree, checked, parts, previous, &file, options)?;
			let Some((mut compilation, lowered)) = finished else {
				if !is_shared {
					return Err(InternalError::unexplained(&file));
				}
				(known, is_shared) = (None, false);
				continue;
			};
			if let Some(program) = &mut compilation.program {
				program.libraries = self.libraries.clone();
			}
			let program = memory.zip(lowered);
			let program = program.map(|(memory, lowered)| Known { memory, lowered });
			let answer = Answer {
				inputs: texts.identity(loaded.iter().copied()),
				files: loaded.into_iter().collect(),
				reads,
				compilation: compilation.clone(),
			};
			session.publish(key, answer, program);
			return Ok(compilation);
		}
	}
}

/// The texts of the files, each read once in a compilation.
struct Texts<'a> {
	project: &'a Project,
	target: Target,
	overflow_checks: bool,
	read: BTreeMap<usize, Cow<'a, str>>,
	/// The functions that the compiler writes, by name.
	derived: BTreeMap<String, String>,
}

impl<'a> Texts<'a> {
	fn new(project: &'a Project, target: Target, overflow_checks: bool) -> Self {
		let read = project.sources.iter();
		let read = read.map(|(&index, text)| (index, Cow::Borrowed(text.as_str())));
		let derived = project.codebase.derived();
		let derived = derived.map(|index| (index, Cow::Borrowed(fa_std::DERIVED)));
		Self {
			project,
			target,
			overflow_checks,
			read: read.chain(derived).collect(),
			derived: BTreeMap::new(),
		}
	}

	fn read(&mut self, file: usize) -> Result<(), Box<Compilation>> {
		if let Entry::Vacant(text) = self.read.entry(file) {
			let Project {
				codebase, paths, ..
			} = self.project;
			if codebase.is_standard(file) {
				let path = &codebase.files[file].path;
				let settings = &self.project.settings;
				text.insert(fa_std::text(path).map_or_else(
					|| settings::text(path, settings, self.target, self.overflow_checks).into(),
					Cow::Borrowed,
				));
				return Ok(());
			}
			let path = &paths[file];
			let read = fs::read_to_string(path).map_err(|error| unreadable(path, error))?;
			text.insert(Cow::Owned(read));
		}
		Ok(())
	}

	/// Names these files, their texts and their neighbors.
	fn identity(&self, files: impl Iterator<Item = usize>) -> u64 {
		let texts: Vec<_> = files.map(|file| (file, &self.read[&file])).collect();
		identity((&self.project.codebase, &self.project.libraries, texts))
	}

	/// Adds functions to the file of those that the compiler writes.
	fn derive(&mut self, functions: Vec<(String, String)>, loaded: &mut BTreeSet<usize>) {
		let Some(file) = self
			.project
			.codebase
			.derived()
			.filter(|_| !functions.is_empty())
		else {
			return;
		};
		self.derived.extend(functions);
		let texts = self.derived.values().map(String::as_str);
		self.read.insert(
			file,
			Cow::Owned(fa_std::DERIVED.to_owned() + &texts.collect::<String>()),
		);
		loaded.insert(file);
	}

	/// Loads the files that these ones name, and those that they name themselves: each file is parsed
	/// once here, and once with the others. Gives how many it parsed.
	fn load_named(&mut self, loaded: &mut BTreeSet<usize>) -> Result<usize, Box<Compilation>> {
		let mut parsed = 0;
		let mut found = loaded.clone();
		while !found.is_empty() {
			let files = self.parse(&found)?;
			parsed += found.len();
			if files.tree.has_errors() {
				break;
			}
			let order: Vec<_> = found.into_iter().collect();
			let named = named_files(&files, &self.project.codebase, &order, self.target);
			found = named.difference(loaded).copied().collect();
			loaded.extend(&found);
		}
		Ok(parsed)
	}

	fn parse(&mut self, files: &BTreeSet<usize>) -> Result<ParsedFiles, Box<Compilation>> {
		for &file in files {
			self.read(file)?;
		}
		let paths = files
			.iter()
			.map(|&file| self.project.paths[file].to_string_lossy());
		let paths: Vec<_> = paths.collect();
		let texts = files.iter().map(|file| self.read[file].as_ref());
		let named: Vec<_> = paths.iter().map(Cow::as_ref).zip(texts).collect();
		Ok(fa_parser::parse_files(&named))
	}
}

fn unreadable(path: &Path, error: io::Error) -> Box<Compilation> {
	Box::new(Compilation {
		file: path.display().to_string(),
		diagnostics: vec![fa_parser::Diagnostic::error(
			format!("cannot read module source: {error}"),
			fa_parser::SourceSpan::new(0, 0),
		)],
		program: None,
		source_map: fa_parser::SourceMap::new(""),
	})
}
