//! Checks that share their work must give the program of a check alone: a check after an earlier
//! one of the same sources, even when it takes every function from it, and the checks of the parts
//! of a program.

use std::fs;
use std::panic::catch_unwind;
use std::path::Path;

use fa_checker::{Diagnostic, Memory, Target, check_after};
use fa_codebase_parser::Codebase;
use fa_conformance::on_every_core;
use fa_driver::{Compilation, Project, Session};
use fa_lowering::{Lowered, lower_after};
use fa_parser::{ParsedFiles, parse_files};

#[test]
fn every_program_is_the_same_with_the_functions_of_other_checks() {
	let mut entries = Vec::new();
	for level in fa_conformance::levels() {
		entries.extend(fa_conformance::programs(&level));
	}
	let folders = fa_conformance::module_programs();
	entries.extend(folders.iter().map(|folder| folder.join("main.fa")));
	let results = on_every_core(&entries, |entry| {
		let result = catch_unwind(|| compare(&Sources::load(entry)));
		let result = result.unwrap_or_else(|_| Err("the compiler stops".to_owned()));
		result.map_err(|message| format!("{}: {message}", entry.display()))
	});
	let reused: usize = results.iter().flatten().map(|counts| counts.0).sum();
	let whole: usize = results.iter().flatten().map(|counts| counts.1).sum();
	let failures: Vec<_> = results.into_iter().filter_map(Result::err).collect();
	assert!(
		failures.is_empty(),
		"{}\n{}",
		failures.len(),
		failures.join("\n\n")
	);
	assert!(
		reused > 10_000,
		"only {reused} functions came from another check"
	);
	assert!(whole < 10, "{whole} valid programs had no part");
}

/// The compiler answers these programs before the parts of the last check can end.
#[test]
fn a_program_with_values_of_the_compiler_is_the_same_in_parts() {
	let mut entries = Vec::new();
	for level in fa_conformance::levels() {
		entries.extend(fa_conformance::programs(&level));
	}
	entries.retain(|entry| fs::read_to_string(entry).unwrap().contains('@'));
	let folders = fa_conformance::module_programs();
	entries.extend(folders.iter().map(|folder| folder.join("main.fa")));
	let shared = on_every_core(&entries, |entry| {
		let compile = |parts| {
			let mut session = Session::default();
			session.parts = Some(parts);
			let project = Project::standalone(entry).unwrap();
			let compilation = project.compile_in(&mut session, Target::Native, true);
			let Compilation {
				diagnostics,
				program,
				..
			} = compilation.unwrap();
			let program = program.map(|program| program.to_string());
			(format!("{diagnostics:#?}"), program, session.work.parts > 0)
		};
		let (alone, parts) = (compile(1), compile(4));
		assert_eq!(parts.0, alone.0, "{}", entry.display());
		assert_eq!(parts.1, alone.1, "{}", entry.display());
		parts.2
	});
	let shared = shared.into_iter().filter(|&is_shared| is_shared).count();
	assert!(shared > 20, "only {shared} programs were checked in parts");
}

/// Gives how many functions came from another check, and how many times no part was possible.
fn compare(sources: &Sources) -> Result<(usize, usize), String> {
	let [mut reused, mut whole] = [0, 0];
	for target in [Target::Bun, Target::Native] {
		let alone = sources.build(None, target, 1);
		let parts = sources.build(None, target, sources.loaded.len().max(2));
		reused += parts.same("in parts", &alone)?;
		whole += usize::from(alone.memory.is_some() && parts.parts == 0);
		for (name, earlier) in [("after a check", &alone), ("after parts", &parts)] {
			let after = sources.build(Some(earlier), target, 1);
			reused += after.same(name, &alone)?;
		}
	}
	Ok((reused, whole))
}

struct Sources {
	codebase: Codebase,
	files: ParsedFiles,
	loaded: Vec<usize>,
	/// The position of the entry in `loaded`.
	entry: usize,
}

struct Build {
	diagnostics: Vec<Diagnostic>,
	/// Absent when there is an error.
	memory: Option<Memory>,
	program: Option<Lowered>,
	/// How many functions came from another check.
	reused: usize,
	/// How many checks shared the work.
	parts: usize,
}

impl Sources {
	/// Loads the files that the entry needs.
	fn load(entry: &Path) -> Self {
		let (codebase, index) = Codebase::scan_standalone(entry).unwrap();
		let mut loaded = vec![index];
		loop {
			let files = loaded.iter().map(|&index| {
				let path = &codebase.files[index].path;
				let text = fs::read_to_string(entry.with_file_name(path)).unwrap();
				(path.clone(), text)
			});
			let texts: Vec<_> = files.collect();
			let texts: Vec<_> = (texts.iter())
				.map(|(path, text)| (path.as_str(), text.as_str()))
				.collect();
			let sources = Self {
				files: parse_files(&texts),
				entry: loaded.binary_search(&index).unwrap(),
				codebase: codebase.clone(),
				loaded,
			};
			let mut missing = Vec::new();
			if !sources.files.tree.has_errors() {
				for target in [Target::Bun, Target::Native] {
					missing.extend(sources.check(None, target, 1).err().into_iter().flatten());
				}
			}
			if missing.is_empty() {
				return sources;
			}
			loaded = sources.loaded;
			loaded.extend(missing);
			loaded.sort_unstable();
			loaded.dedup();
		}
	}

	fn check(
		&self,
		previous: Option<&Memory>,
		target: Target,
		parts: usize,
	) -> Result<fa_checker::Recheck, Vec<usize>> {
		let (files, loaded) = (&self.files, &self.loaded);
		check_after(
			previous,
			files,
			&self.codebase,
			loaded,
			self.entry,
			target,
			Some(parts),
			&Default::default(),
		)
	}

	fn build(&self, earlier: Option<&Build>, target: Target, parts: usize) -> Build {
		let mut build = Build {
			diagnostics: self.files.tree.diagnostics.clone(),
			memory: None,
			program: None,
			reused: 0,
			parts: 0,
		};
		if self.files.tree.has_errors() {
			return build;
		}
		let previous = earlier.and_then(|earlier| earlier.memory.as_ref());
		let recheck = (self.check(previous, target, parts)).expect("every file is loaded");
		build.diagnostics.extend(recheck.checked.diagnostics);
		build.memory = recheck.memory;
		if let Some(program) = &recheck.checked.program {
			let reused = program.functions.iter().filter(|f| f.is_reused);
			build.reused = reused.count();
			build.parts = recheck.parts.len();
			let previous = (previous.is_some()).then(|| earlier.unwrap().program.clone().unwrap());
			let file = &self.codebase.files[self.loaded[self.entry]].path;
			let map = &self.files.tree.source_map;
			match lower_after(previous, recheck.parts, program, file, map, true) {
				Ok(lowered) => build.program = Some(lowered),
				Err(errors) if errors.is_empty() => return self.build(None, target, 1),
				Err(errors) => build.diagnostics.extend(errors),
			}
		}
		if build.program.is_none() {
			build.memory = None;
		}
		build
	}
}

impl Build {
	/// Gives how many functions came from another check, when this program is the expected one.
	fn same(&self, name: &str, expected: &Self) -> Result<usize, String> {
		let [found, wanted] = [self, expected].map(|build| format!("{:#?}", build.diagnostics));
		if found != wanted {
			return Err(format!("diagnostics differ {name}:\n{found}\n{wanted}"));
		}
		let [found, wanted] = [self, expected].map(|build| {
			let program = build.program.as_ref();
			program.map_or_else(String::new, |lowered| lowered.program.to_string())
		});
		if found != wanted {
			let lines = found.lines().zip(wanted.lines()).enumerate();
			let first = { lines }.find(|(_, (found, wanted))| found != wanted);
			return Err(format!("programs differ {name}: {first:?}"));
		}
		let [found, wanted] = [self, expected].map(|build| build.remembered());
		if found != wanted {
			let lines = found.iter().zip(&wanted);
			let first = { lines }.find(|(found, wanted)| found != wanted);
			return Err(format!("memories differ {name}: {first:#?}"));
		}
		Ok(self.reused)
	}

	/// What the next check can use. A part can go deeper from its first body: the depth, which
	/// only limits what the next check takes, is left out.
	fn remembered(&self) -> Vec<String> {
		let memory = format!("{:#?}", self.memory);
		let lines = memory.lines().filter(|line| !line.contains("deepest: "));
		lines.map(str::to_owned).collect()
	}
}
