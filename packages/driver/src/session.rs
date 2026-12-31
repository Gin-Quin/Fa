//! What a process keeps between two compilations of the same sources. A session changes how much
//! work a compilation does, never its answer. `design/incremental-compilation.md` gives the
//! rules.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use fa_checker::{Memory, Read, Target};
use fa_codegen_native::{Linker, Options};
use fa_lowering::Lowered;

use crate::{Compilation, NativeFailure, Program};

/// How many entries keep their last program.
const RETAINED: usize = 8;

/// The last compilations of a process, for the next ones.
#[derive(Default)]
pub struct Session {
	/// The most recent first.
	states: Vec<State>,
	linker: Linker,
	/// How many checks share a program that starts from nothing. Its size decides otherwise.
	pub parts: Option<usize>,
	/// What the last compilation did.
	pub work: Work,
}

/// The work of a compilation, by stage.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Work {
	/// How many files were parsed, again when the check asks for another one.
	pub parsed: usize,
	/// The files whose bodies were checked.
	pub checked: Vec<PathBuf>,
	/// How many checks shared the bodies of the program, when there were several.
	pub parts: usize,
	/// How many functions were lowered.
	pub lowered: usize,
	/// How many units of machine code were generated for an executable.
	pub generated: usize,
}

/// The programs of two keys share nothing that depends on the target or on the checks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Key<'a> {
	pub entry: &'a Path,
	pub target: Target,
	pub overflow_checks: bool,
}

struct State {
	entry: PathBuf,
	target: Target,
	overflow_checks: bool,
	answer: Answer,
	program: Option<Arc<Known>>,
}

/// The last answer for one key, right as long as the files that it read are the same.
pub(crate) struct Answer {
	pub files: Vec<usize>,
	/// The identity of these files, their texts and their neighbors.
	pub inputs: u64,
	/// What the compiler read for the program.
	pub reads: Vec<(Read, fa_checker::Answer)>,
	pub compilation: Compilation,
}

/// The last program without error, with what the next check can take from its files.
pub(crate) struct Known {
	pub memory: Memory,
	pub lowered: Lowered,
}

impl Session {
	/// Writes the executable of a program compiled for the native target.
	pub fn executable(
		&mut self,
		program: &Program,
		optimize: bool,
		path: &Path,
	) -> Result<(), NativeFailure> {
		let options = Options {
			optimize,
			checked: false,
		};
		self.linker.build(program, options, path)?;
		self.work.generated = self.linker.compiled;
		Ok(())
	}

	pub(crate) fn answer(&self, key: Key) -> Option<&Answer> {
		let state = self.states.iter().find(|state| state.key() == key);
		state.map(|state| &state.answer)
	}

	/// A program to start from: that of the same entry, else the last one.
	pub(crate) fn known(&self, key: Key) -> Option<Arc<Known>> {
		let same = self.states.iter().filter(|state| state.key() == key);
		let others = self.states.iter().filter(|state| {
			state.target == key.target && state.overflow_checks == key.overflow_checks
		});
		same.chain(others).find_map(|state| state.program.clone())
	}

	/// Keeps an answer. One without a program keeps the last program.
	pub(crate) fn publish(&mut self, key: Key, answer: Answer, program: Option<Known>) {
		let position = self.states.iter().position(|state| state.key() == key);
		let before = position.and_then(|position| self.states.remove(position).program);
		let state = State {
			entry: key.entry.to_owned(),
			target: key.target,
			overflow_checks: key.overflow_checks,
			answer,
			program: program.map(Arc::new).or(before),
		};
		self.states.insert(0, state);
		self.states.truncate(RETAINED);
	}
}

impl State {
	fn key(&self) -> Key<'_> {
		Key {
			entry: &self.entry,
			target: self.target,
			overflow_checks: self.overflow_checks,
		}
	}
}
