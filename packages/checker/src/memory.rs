//! What a check keeps for the next one. After an edit most files have the same text and the
//! files that they use promise the same: the bodies of their functions need no new check.
//! Everything else is always checked. `design/incremental-compilation.md` gives the rules.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use fa_codebase_parser::Codebase;
use fa_parser::tokenize::tokenize;
use fa_parser::tokens::TokenKind;
use fa_parser::{Diagnostic, ParsedFiles, SourceSpan};

use crate::check::Checker;
use crate::checked::{Local, LocalId, MAXIMUM_DEPTH, ModuleId, StoredCode, Target, Type};
use crate::functions::Told;
use crate::graph::{Action, Node};
use crate::identity::identity;
use crate::modules::{Use, is_renderer};
use crate::syntax::{self, DISPLAY, RENDER, View, exported_component};

/// The last program without error, by the files of its codebase.
#[derive(Debug)]
pub struct Memory {
	/// The paths, the renderers and the target that every file depends on.
	settings: u64,
	entry: usize,
	files: Vec<Option<Arc<Record>>>,
	errors: ErrorUses,
	/// The deepest nesting that a check has met.
	deepest: usize,
	/// Whether the parts of one build made it: see [`crate::parts`].
	is_shared: bool,
	/// What the check of a part found about the files of the others: what they use, and the
	/// warnings of their generic declarations.
	other_uses: Vec<(usize, usize, Use)>,
	other_warnings: Vec<(usize, Diagnostic)>,
}

/// `Error` holds the errors of every file. The ones that a generic type makes in a body are
/// known only when that body is checked.
#[derive(Clone, Copy, Debug, Default)]
struct ErrorUses {
	all: bool,
	specialized: bool,
}

/// What a file promises, what it uses and what its functions do.
#[derive(Clone, Debug)]
struct Record {
	contents: u64,
	interface: u64,
	/// What the bodies tell the callers.
	inferred: u64,
	declares_errors: bool,
	/// Whether each check must read its bodies: see [`Checker::needs_program`].
	needs_program: bool,
	uses: BTreeMap<usize, Use>,
	/// Its functions, and the specialized ones that they need.
	functions: Vec<Arc<Outline>>,
	/// Those of its generic declarations.
	warnings: Vec<Diagnostic>,
}

/// A [`Node`] with identities in place of positions.
#[derive(Debug)]
pub(crate) struct Outline {
	identity: u64,
	named: Vec<u64>,
	calls: Vec<u64>,
	/// Each one with whether a task keeps it, and the field that holds its worker.
	actions: Vec<(u64, bool, Option<u64>)>,
	renewed: BTreeSet<u64>,
	handlers: Vec<u64>,
	destroys: Vec<u64>,
	ends: Vec<u64>,
	modules: Vec<u64>,
	reads: Vec<u64>,
	writes: Vec<u64>,
	changes: Vec<u64>,
	stored: StoredCode,
	acts: bool,
	infers_failures: bool,
	pub told: Option<Told>,
	/// Each one with the file of its spans, which are relative to its start.
	warnings: Vec<(usize, Diagnostic)>,
}

/// The files of a check beside what is known of them.
#[derive(Default)]
pub(crate) struct Revision {
	files: Vec<File>,
	settings: u64,
	/// The position of the entry in the codebase.
	entry: usize,
	errors: ErrorUses,
	deepest: usize,
	/// The functions of the files that were not selected when this check started.
	outlines: HashMap<u64, Arc<Outline>>,
	/// The types that these functions can name.
	pub(crate) declared: HashMap<u64, Type>,
	/// Whether the files were not compared, or need something that is missing: check them all.
	pub(crate) is_stale: bool,
	/// Whether the check itself showed that more files need one: start again with them.
	pub(crate) grows: bool,
	/// Whether several checks share the files of one build: nothing changes between them.
	pub(crate) is_shared: bool,
	/// Whether it reads some of these files only, for the check of the whole program.
	pub(crate) is_part: bool,
}

struct File {
	/// Its position in the codebase.
	index: usize,
	/// The last one, which can be of another text.
	record: Option<Arc<Record>>,
	contents: u64,
	/// Zero as long as nothing read it.
	interface: u64,
	inferred: u64,
	/// Whether to check its bodies.
	is_selected: bool,
	/// Whether it promises something else than its record.
	is_changed: bool,
}

impl Memory {
	/// Whether it comes from the same paths, renderers and target.
	pub(crate) fn fits(&self, settings: u64) -> bool {
		self.settings == settings
	}

	/// Joins what the checks of different files found. Gives nothing when one of them knows more
	/// about a file than the check of that file.
	pub(crate) fn joined(parts: Vec<Self>) -> Option<Self> {
		let mut joined = parts.into_iter().reduce(|mut memory, other| {
			for (file, other) in memory.files.iter_mut().zip(other.files) {
				*file = file.take().or(other);
			}
			memory.errors.all |= other.errors.all;
			memory.errors.specialized |= other.errors.specialized;
			memory.deepest = memory.deepest.max(other.deepest);
			memory.other_uses.extend(other.other_uses);
			memory.other_warnings.extend(other.other_warnings);
			memory
		})?;
		let record = |file: usize| joined.files[file].as_ref();
		let are_known = (joined.other_uses.iter()).all(|&(file, used, how)| {
			let known = record(file).and_then(|record| record.uses.get(&used));
			known.is_some_and(|known| known.with(how) == *known)
		}) && (joined.other_warnings.iter())
			.all(|(file, warning)| record(*file).is_some_and(|r| r.warnings.contains(warning)));
		joined.other_uses.clear();
		joined.other_warnings.clear();
		are_known.then_some(joined)
	}
}

impl Revision {
	/// Compares the text of the files with the memory. Without one, every file is new.
	pub(crate) fn new<'a>(
		memory: Option<&Memory>,
		files: impl Iterator<Item = (usize, &'a str)> + Clone,
		(entry, settings): (usize, u64),
	) -> Self {
		let entries = [memory.map_or(entry, |memory| memory.entry), entry];
		let is_loaded: HashSet<_> = files.clone().map(|(index, _)| index).collect();
		let is_shared = memory.is_some_and(|memory| memory.is_shared);
		let files = files.map(|(index, text)| {
			let contents = identity(text);
			let record = memory.and_then(|memory| memory.files[index].clone());
			let is_known = record.as_ref().is_some_and(|record| {
				record.contents == contents
					&& (entries[0] == entries[1] || !entries.contains(&index))
					&& record.uses.iter().all(|(used, _)| is_loaded.contains(used))
			});
			File {
				index,
				contents,
				interface: 0,
				inferred: 0,
				is_selected: !is_known || record.as_ref().is_some_and(|r| r.needs_program),
				is_changed: record.is_none() && !is_shared,
				record,
			}
		});
		Self {
			files: files.collect(),
			settings,
			entry,
			errors: memory.map_or(ErrorUses::default(), |memory| memory.errors),
			deepest: memory.map_or(0, |memory| memory.deepest),
			is_shared,
			..Self::default()
		}
	}

	/// Selects these files only: other checks of the same build read the bodies of the others.
	pub(crate) fn part(mut self, selected: Range<usize>) -> Self {
		for (position, file) in self.files.iter_mut().enumerate() {
			file.is_selected = selected.contains(&position);
			file.is_changed = false;
		}
		self.is_shared = true;
		self.is_part = true;
		self
	}

	/// Whether the next check can use this one.
	pub(crate) fn is_recorded(&self) -> bool {
		!self.files.is_empty()
	}

	pub(crate) fn outline(&self, function: u64) -> Option<Arc<Outline>> {
		self.outlines.get(&function).cloned()
	}

	/// The files whose bodies were checked, by their positions in the codebase.
	pub(crate) fn read(&self) -> Vec<usize> {
		let read = (self.files.iter()).filter(|file| file.is_selected || self.is_shared);
		read.map(|file| file.index).collect()
	}

	/// Whether it takes something from an earlier check.
	pub(crate) fn is_partial(&self) -> bool {
		self.files.iter().any(|file| !file.is_selected)
	}

	/// Whether it takes the bodies of this file from the earlier check.
	pub(crate) fn knows(&self, file: usize) -> bool {
		self.files.get(file).is_some_and(|file| !file.is_selected)
	}

	/// Selects the files that a changed promise reaches, and those that copy selected code.
	/// Gives whether there are more of them than before.
	fn propagate(&mut self, fresh: &[(usize, usize, Use)]) -> bool {
		let places: HashMap<_, _> = (self.files.iter().map(|file| file.index).zip(0..)).collect();
		let known = self.files.iter().enumerate().flat_map(|(file, state)| {
			let uses = state.record.iter().flat_map(|record| &record.uses);
			uses.map(move |(&used, &how)| (file, used, how))
		});
		let known = known.filter_map(|(file, used, how)| Some((file, *places.get(&used)?, how)));
		let uses: Vec<_> = known.chain(fresh.iter().copied()).collect();
		let selected = |files: &[File]| files.iter().filter(|file| file.is_selected).count();
		let before = selected(&self.files);
		let mut is_done = false;
		while !is_done {
			is_done = true;
			for &(file, used, how) in &uses {
				let File {
					is_selected,
					is_changed,
					..
				} = self.files[used];
				let file = &mut self.files[file];
				if !file.is_selected && (is_changed || how.copies && is_selected)
					|| !file.is_changed && is_changed && how.promises
				{
					file.is_selected = true;
					file.is_changed |= is_changed && how.promises;
					is_done = false;
				}
			}
		}
		selected(&self.files) > before
	}
}

impl<'tree> Checker<'tree> {
	/// Whether an earlier check already read the body of this function and nothing changed.
	pub(crate) fn is_known(&self, function: usize) -> bool {
		let entry = &self.functions[function];
		(entry.file).is_some_and(|file| self.revision.knows(file)) && !entry.forwards()
	}

	/// Chooses the files whose bodies need a check, once the declarations are read.
	pub(crate) fn compare_files(&mut self) {
		if !self.revision.is_recorded() {
			return;
		}
		let mut hidden = self.hidden_bodies();
		for (file, hidden) in hidden.iter_mut().enumerate() {
			let range = self.file_range(file);
			let state = &mut self.revision.files[file];
			let record = state.record.as_deref();
			if state.interface == 0 && (state.is_selected || record.is_some()) {
				state.interface = match record {
					_ if self.modules.is_platform(file) => state.contents,
					Some(record) if record.contents == state.contents => record.interface,
					_ => interface(&self.tree.source[range.clone()], range.start, hidden),
				};
			}
			let is_same = |record: &Record| record.interface == state.interface;
			state.is_changed |= !self.revision.is_shared && !record.is_some_and(is_same);
		}
		self.follow_uses();
		self.revision.grows = false;
		if self.revision.is_partial() {
			let known = self.revision.files.iter().filter(|file| !file.is_selected);
			let records = known.filter_map(|file| file.record.as_ref());
			let outlines = records.flat_map(|record| record.functions.iter());
			let outlines = outlines.map(|outline| (outline.identity, outline.clone()));
			self.revision.outlines = outlines.collect();
			self.revision.declared = self.declared_identities();
		}
	}

	/// The bodies whose text tells nothing to the callers, by file: what they infer is compared.
	fn hidden_bodies(&self) -> Vec<Vec<SourceSpan>> {
		let mut hidden = vec![Vec::new(); self.revision.files.len()];
		for entry in &self.functions {
			let (Some(file), Some(body)) = (entry.file, entry.hidden_body()) else {
				continue;
			};
			// The callers write the properties of a component.
			match syntax::component(self.tree, body) {
				Some(statements) => {
					let is_property = |&&index: &&usize| {
						matches!(syntax::view(self.tree, index), View::Property { .. })
					};
					let others = statements.iter().filter(|index| !is_property(index));
					hidden[file].extend(others.map(|&index| self.span(index)));
				}
				None => hidden[file].push(self.span(body)),
			}
		}
		for body in self.closed_templates() {
			let span = self.span(body);
			hidden[self.tree.source_map.file_index(span.start)].push(span);
		}
		hidden
	}

	pub(crate) fn file_range(&self, file: usize) -> Range<usize> {
		let range = self.tree.source_map.file_range(file);
		range.start..range.end.min(self.tree.source.len())
	}

	/// Another part keeps the functions of the other files, even those that this one needed, with
	/// the ones that only they need: the lowering needs a closure beside the code that creates it.
	pub(crate) fn leave_others(&mut self) {
		let is_own = |&function: &usize| {
			let file = self.functions[function].file;
			file.is_some_and(|file| !self.revision.knows(file))
		};
		let own = (0..self.functions.len()).filter(is_own).collect();
		let own: HashSet<_> = self.unit(own).into_iter().collect();
		for (function, entry) in self.functions.iter_mut().enumerate() {
			if let Some(checked) = &mut entry.checked {
				checked.is_reused = !own.contains(&function);
			}
		}
	}

	/// Compares what the checked bodies tell their callers.
	pub(crate) fn follow_changes(&mut self) {
		let mut inferred = vec![0; self.revision.files.len()];
		for entry in &self.functions {
			if let Some(file) = entry.file
				&& self.revision.files.get(file).is_some_and(|f| f.is_selected)
			{
				let told = (entry.identity, self.inferences(entry));
				inferred[file] = identity((inferred[file], told));
			}
		}
		for (file, inferred) in self.revision.files.iter_mut().zip(inferred) {
			if file.is_selected {
				let record = file.record.as_ref();
				file.inferred = inferred;
				file.is_changed |= record.is_some_and(|record| record.inferred != inferred);
			}
		}
		if self.revision.is_partial() {
			self.revision.grows = self.follow_uses();
		}
	}

	fn follow_uses(&mut self) -> bool {
		if self.revision.is_shared {
			return false;
		}
		let grows = self.revision.propagate(&self.modules.uses());
		let declares = self.error_files();
		let revision = &mut self.revision;
		let mut files = revision.files.iter().zip(&declares);
		if revision.errors.all
			&& revision.is_partial()
			&& files.any(|(file, now)| {
				let before = file.record.as_ref().is_some_and(|r| r.declares_errors);
				file.is_changed && (*now || before)
			}) {
			for file in &mut revision.files {
				file.is_selected = true;
			}
			return true;
		}
		grows
	}

	fn error_files(&self) -> Vec<bool> {
		let mut declares = vec![false; self.revision.files.len()];
		for position in 0..self.declared_types.len() {
			if self.declared_errors_at(position) {
				let name = self.declared_types[position].name;
				declares[self.tree.source_map.file_index(name.start as usize)] = true;
			}
		}
		declares
	}

	/// Gives each function that was not checked what the earlier check found.
	pub(crate) fn recall(&mut self) {
		if self.revision.is_partial() {
			self.revision.is_stale = self.recall_functions().is_none();
		}
	}

	/// Gives nothing when something that a function needs is missing.
	fn recall_functions(&mut self) -> Option<()> {
		let outlines = std::mem::take(&mut self.revision.outlines);
		let functions = self.functions.iter().map(|entry| entry.identity);
		let mut places: HashMap<_, _> = functions.zip(0..).collect();
		for function in 0..self.functions.len() {
			if self.is_known(function) && self.functions[function].checked.is_none() {
				self.recall_function(function)?;
			}
		}
		let mut recalled = Vec::new();
		for outline in outlines.into_values() {
			let place = match places.get(&outline.identity) {
				Some(&place) => {
					let checked = self.functions.get(place).map(|entry| &entry.checked);
					if !checked.is_some_and(|f| f.as_ref().is_some_and(|f| f.is_reused)) {
						// A caller needed its body, or another file needs it too.
						continue;
					}
					place
				}
				None => {
					self.graph.push(Node::default());
					places.insert(outline.identity, self.graph.len() - 1);
					self.graph.len() - 1
				}
			};
			recalled.push((place, outline));
		}
		let modules = self.globals.storage().into_iter().map(|m| m.identity);
		let modules: HashMap<_, _> = modules.zip((0..).map(ModuleId)).collect();
		for (place, outline) in recalled {
			let node = outline.node(&places, &modules)?;
			if let Some(entry) = self.functions.get_mut(place) {
				let body = &mut entry.checked.as_mut()?.body;
				for &module in &node.modules {
					let mut slot = Local::plain(self.globals.module(module).value_type);
					slot.writes_through = node.writes.contains(&module);
					body.locals.push(slot);
					body.modules
						.push((LocalId(body.locals.len() as u32 - 1), module));
				}
			}
			self.graph[place] = node;
			for (file, warning) in &outline.warnings {
				self.recall_warning(*file, warning);
			}
		}
		Some(())
	}

	/// A warning in a selected file comes from this check, which read it again. The parts of one
	/// build do not say which of them read it: the same warning can come twice.
	fn recall_warning(&mut self, index: usize, warning: &Diagnostic) {
		let files = &self.revision.files;
		let Ok(file) = files.binary_search_by_key(&index, |file| file.index) else {
			return;
		};
		if !files[file].is_selected {
			let start = self.file_range(file).start;
			self.diagnostics.push(moved(warning, |place| place + start));
		}
	}

	/// The warnings of the generic declarations that were not read again.
	pub(crate) fn recall_generic_warnings(&mut self) {
		for file in 0..self.revision.files.len() {
			let state = &self.revision.files[file];
			if let Some(record) = state.record.clone().filter(|_| !state.is_selected) {
				for warning in &record.warnings {
					self.recall_warning(self.revision.files[file].index, warning);
				}
			}
		}
	}

	/// Whether the answer could differ from the one of a check that reads every body.
	pub(crate) fn must_read_everything<'a>(
		&self,
		mut diagnostics: impl Iterator<Item = &'a Diagnostic>,
	) -> bool {
		let revision = &self.revision;
		let map = &self.tree.source_map;
		let is_elsewhere = |diagnostic: &Diagnostic| {
			diagnostic.is_error() && revision.knows(map.file_index(diagnostic.span.start))
		};
		revision.is_partial()
			&& (revision.is_stale
				|| revision.deepest + self.deepest > MAXIMUM_DEPTH
				|| self.error_uses().is_hard_to_know()
				|| diagnostics.any(is_elsewhere))
	}

	fn error_uses(&self) -> ErrorUses {
		let before = self.revision.errors;
		let is_partial = self.revision.is_partial();
		ErrorUses {
			all: self.error_types.all.is_some() || is_partial && before.all,
			specialized: self.error_types.is_specialized || is_partial && before.specialized,
		}
	}

	/// What the next check can take from this one, before the program leaves the checker.
	pub(crate) fn remember(&self) -> Option<Memory> {
		let revision = &self.revision;
		let errors = self.error_uses();
		if !revision.is_recorded() || errors.is_hard_to_know() {
			return None;
		}
		let codebase = self.modules.codebase();
		let declares = self.error_files();
		let mut roots = vec![Vec::new(); revision.files.len()];
		for (function, entry) in self.functions.iter().enumerate() {
			if let Some(file) = entry.file {
				roots[file].push(function);
			}
		}
		let mut outlines = HashMap::new();
		let mut files = vec![None; codebase.files.len()];
		for (file, state) in revision.files.iter().enumerate() {
			if !state.is_selected {
				files[state.index] = state.record.clone();
				continue;
			}
			let unit = self.unit(std::mem::take(&mut roots[file]));
			let functions = unit.iter().map(|&function| {
				let outline = outlines.entry(function);
				let outline = outline.or_insert_with(|| Arc::new(self.outline(function)));
				outline.clone()
			});
			files[state.index] = Some(Arc::new(Record {
				contents: state.contents,
				interface: state.interface,
				inferred: state.inferred,
				declares_errors: declares[file],
				needs_program: unit.iter().any(|&f| self.functions[f].needs_program),
				functions: functions.collect(),
				uses: BTreeMap::new(),
				warnings: Vec::new(),
			}));
			for used in unit.iter().flat_map(|&f| &self.graph[f].files) {
				let how = Use {
					copies: true,
					promises: false,
				};
				self.modules.note_use(file, *used, how);
			}
		}
		Some(Memory {
			settings: revision.settings,
			entry: revision.entry,
			files,
			errors,
			deepest: 0,
			is_shared: revision.is_part,
			other_uses: Vec::new(),
			other_warnings: Vec::new(),
		})
	}

	/// The functions of a file and the specialized ones that they need, not those of others.
	fn unit(&self, mut unit: Vec<usize>) -> Vec<usize> {
		let mut seen: HashSet<_> = unit.iter().copied().collect();
		let mut next = 0;
		while let Some(node) = unit.get(next).map(|&function| &self.graph[function]) {
			next += 1;
			let destructors = node.destroys.iter().chain(&node.ends);
			for &function in (node.named.iter())
				.chain(&node.calls)
				.chain(&node.handlers)
				.chain(destructors)
			{
				if self.functions[function].file.is_none() && seen.insert(function) {
					unit.push(function);
				}
			}
		}
		unit
	}

	fn outline(&self, function: usize) -> Outline {
		let identities = |functions: &[usize]| -> Vec<_> {
			let identity = functions.iter().map(|&f| self.functions[f].identity);
			let mut identities: Vec<_> = identity.collect();
			identities.sort_unstable();
			identities.dedup();
			identities
		};
		let modules = |ids: &[ModuleId]| -> Vec<_> {
			let identity = ids.iter().map(|&id| self.globals.module(id).identity);
			identity.collect()
		};
		let entry = &self.functions[function];
		let node = &self.graph[function];
		let warnings = entry.warnings.iter().map(|warning| {
			let file = self.tree.source_map.file_index(warning.span.start);
			let start = self.file_range(file).start;
			(
				self.revision.files[file].index,
				moved(warning, |place| place - start),
			)
		});
		Outline {
			identity: entry.identity,
			named: identities(&node.named),
			calls: identities(&node.calls),
			actions: (node.actions.iter())
				.map(|action| {
					let function = self.functions[action.function].identity;
					(function, action.is_kept, action.field)
				})
				.collect(),
			renewed: node.renewed.clone(),
			handlers: identities(&node.handlers),
			destroys: identities(&node.destroys),
			ends: identities(&node.ends),
			modules: modules(&node.modules),
			reads: modules(&node.reads),
			writes: modules(&node.writes),
			changes: modules(&node.changes),
			stored: node.stored,
			acts: node.acts,
			infers_failures: node.infers_failures,
			told: self.told(function),
			warnings: warnings.collect(),
		}
	}

	/// Adds what the generic declarations use and warn about. Nothing is kept when a warning
	/// belongs to a file that this check did not read.
	pub(crate) fn complete(
		&self,
		mut memory: Memory,
		found: &[Diagnostic],
		generic: &[Diagnostic],
	) -> Option<Memory> {
		let files = &self.revision.files;
		for (file, used, how) in self.modules.uses() {
			let [file, used] = [file, used].map(|position| files[position].index);
			let Some(record) = &mut memory.files[file] else {
				memory.other_uses.push((file, used, how));
				continue;
			};
			let known = record.uses.get(&used).copied();
			let all = known.unwrap_or_default().with(how);
			if known != Some(all) {
				Arc::make_mut(record).uses.insert(used, all);
			}
		}
		for warning in generic.iter().filter(|warning| !found.contains(warning)) {
			let file = self.tree.source_map.file_index(warning.span.start);
			let start = self.file_range(file).start;
			let warning = moved(warning, |place| place - start);
			let index = files[file].index;
			let Some(record) = &mut memory.files[index] else {
				memory.other_warnings.push((index, warning));
				continue;
			};
			if !record.warnings.contains(&warning) {
				if !files[file].is_selected {
					return None;
				}
				Arc::make_mut(record).warnings.push(warning);
			}
		}
		memory.deepest = self.deepest.max(match self.revision.is_partial() {
			true => self.revision.deepest,
			false => 0,
		});
		Some(memory)
	}
}

impl ErrorUses {
	/// `Error` then depends on the bodies that specialize an error.
	fn is_hard_to_know(self) -> bool {
		self.all && self.specialized
	}
}

impl Outline {
	fn node(&self, places: &HashMap<u64, usize>, modules: &HashMap<u64, ModuleId>) -> Option<Node> {
		let functions = |identities: &[u64]| -> Option<Vec<_>> {
			identities
				.iter()
				.map(|id| places.get(id).copied())
				.collect()
		};
		let modules = |identities: &[u64]| -> Option<Vec<_>> {
			identities
				.iter()
				.map(|id| modules.get(id).copied())
				.collect()
		};
		let action = |&(function, is_kept, field): &(u64, bool, Option<u64>)| {
			let function = *places.get(&function)?;
			Some(Action {
				function,
				is_kept,
				field,
			})
		};
		Some(Node {
			actions: (self.actions.iter()).map(action).collect::<Option<_>>()?,
			renewed: self.renewed.clone(),
			named: functions(&self.named)?,
			calls: functions(&self.calls)?,
			handlers: functions(&self.handlers)?,
			destroys: functions(&self.destroys)?,
			ends: functions(&self.ends)?,
			modules: modules(&self.modules)?,
			reads: modules(&self.reads)?,
			writes: modules(&self.writes)?,
			changes: modules(&self.changes)?,
			stored: self.stored,
			acts: self.acts,
			files: Default::default(),
			infers_failures: self.infers_failures,
		})
	}
}

/// What every file depends on. An element holds the functions that each renderer of the program
/// needs.
pub(crate) fn settings(
	files: &ParsedFiles,
	codebase: &Codebase,
	loaded: &[usize],
	entry: usize,
	target: Target,
) -> u64 {
	let renderers = loaded.iter().enumerate();
	let renderers = renderers.filter(|&(_, &index)| is_renderer(codebase, index));
	let marks = |text: &str| [RENDER, DISPLAY].map(|mark| text.contains(mark));
	let renderers = renderers.map(|(file, index)| (index, marks(files.text(file))));
	let renderers: Vec<_> = renderers.collect();
	let displays_root = exported_component(&files.tree, files.roots[entry]).is_some();
	identity((codebase, renderers, displays_root, target))
}

/// The tokens of a file without its comments and these bodies.
fn interface(text: &str, start: usize, hidden: &mut [SourceSpan]) -> u64 {
	hidden.sort_unstable_by_key(|span| span.start);
	let mut hidden = hidden.iter().peekable();
	let mut tokens = Vec::new();
	for token in tokenize(text) {
		let place = start + token.start;
		while hidden.next_if(|span| span.end <= place).is_some() {}
		let is_hidden = hidden.peek().is_some_and(|span| span.start <= place);
		let is_comment = matches!(
			token.kind,
			TokenKind::InlineComment | TokenKind::BlockComment
		);
		if !is_hidden && !is_comment {
			tokens.push(&text[token.start..token.end]);
		}
	}
	identity(tokens)
}

/// A diagnostic whose places all move alike.
fn moved(diagnostic: &Diagnostic, place: impl Fn(usize) -> usize) -> Diagnostic {
	let mut moved = diagnostic.clone();
	let related = moved.related.iter_mut().map(|(span, _)| span);
	for span in related.chain([&mut moved.span]) {
		*span = SourceSpan::new(place(span.start), place(span.end));
	}
	moved
}
