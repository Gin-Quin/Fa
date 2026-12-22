//! Collect the sources visible from a program. The codebase owns folder
//! lookup, the parser owns locations and the checker owns name resolution.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use fa_codebase_parser::{Codebase, FileKind, Layout, Root, SourceFile};

use crate::{Compilation, InternalError, Target, finish};

pub struct Project {
	codebase: Codebase,
	entry: usize,
	paths: Vec<PathBuf>,
	sources: BTreeMap<usize, String>,
}

impl Project {
	/// Index the possible neighbors and load the standalone entry.
	pub fn standalone(path: &Path) -> io::Result<Self> {
		let (codebase, entry) = Codebase::scan_standalone_with(path, mentioned_names)?;
		let directory = path.parent().unwrap_or(Path::new(""));
		Self::load(directory, codebase, entry)
	}

	pub(crate) fn load(directory: &Path, codebase: Codebase, entry: usize) -> io::Result<Self> {
		Self::load_from(codebase, entry, |file| directory.join(&file.path))
	}

	pub(crate) fn load_from(
		codebase: Codebase,
		entry: usize,
		resolve: impl Fn(&SourceFile) -> PathBuf,
	) -> io::Result<Self> {
		let mut paths = Vec::new();
		let mut sources = BTreeMap::new();
		for (index, file) in codebase.files.iter().enumerate() {
			let path = resolve(file);
			// A standalone neighbor or another script can be an unrelated
			// program. Only a resolved name can bring it into this entry.
			if index == entry
				|| (file.package == 0 && !matches!(file.root, Root::Standalone | Root::Scripts))
			{
				sources.insert(index, fs::read_to_string(&path)?);
			}
			paths.push(path);
		}
		Ok(Self {
			codebase,
			entry,
			paths,
			sources,
		})
	}

	pub fn compile(
		&self,
		target: Target,
		overflow_checks: bool,
	) -> Result<Compilation, InternalError> {
		let paths: Vec<_> = self
			.paths
			.iter()
			.map(|path| path.to_string_lossy())
			.collect();
		let file = paths[self.entry].as_ref();
		if self.codebase.layout == Layout::Standalone && self.paths.len() == 1 {
			return crate::compile_with_overflow_checks(
				&self.sources[&self.entry],
				file,
				target,
				overflow_checks,
			);
		}
		let evaluating = matches!(
			self.codebase.files[self.entry].kind,
			FileKind::Configuration(_)
		);
		let mut sources: BTreeMap<_, _> = self
			.sources
			.iter()
			.map(|(&index, text)| (index, Cow::Borrowed(text.as_str())))
			.collect();
		// Codebase indices stay fixed. A newly requested module can precede
		// the entry, so map the entry back to its source position each time.
		loop {
			let inputs: Vec<_> = sources
				.iter()
				.map(|(&index, text)| (paths[index].as_ref(), text.as_ref()))
				.collect();
			let files = fa_parser::parse_files(&inputs);
			if files.tree.has_errors() {
				return finish(files.tree, None, file, overflow_checks, evaluating);
			}
			let loaded: Vec<_> = sources.keys().copied().collect();
			let entry = loaded.binary_search(&self.entry).expect("entry is loaded");
			let requested = match fa_checker::check_loaded_modules(
				&files,
				&self.codebase,
				&loaded,
				entry,
				target,
			) {
				Ok(checked) => {
					return finish(files.tree, Some(checked), file, overflow_checks, evaluating);
				}
				Err(indices) => indices,
			};
			for index in requested {
				let path = &self.paths[index];
				let text = match fs::read_to_string(path) {
					Ok(text) => text,
					Err(error) => return Ok(unreadable(path, error)),
				};
				sources.insert(index, Cow::Owned(text));
			}
		}
	}
}

fn unreadable(path: &Path, error: io::Error) -> Compilation {
	Compilation {
		file: path.display().to_string(),
		diagnostics: vec![fa_parser::Diagnostic::error(
			format!("cannot read module source: {error}"),
			fa_parser::SourceSpan::new(0, 0),
		)],
		program: None,
		source_map: fa_parser::SourceMap::new(""),
	}
}

/// Names after the first component of an access are looked up on their
/// receiver. Only the first component can name a sibling or a root.
pub(super) fn mentioned_names(source: &str) -> HashSet<String> {
	use fa_parser::Node;
	let tree = fa_parser::parse(source);
	let mut members = HashSet::new();
	for node in &tree.nodes {
		if let Node::Access { operands } | Node::OptionalAccess { operands } = node {
			members.extend(operands.iter().skip(1).copied());
		}
	}
	tree.nodes
		.iter()
		.enumerate()
		.filter_map(|(index, node)| match node {
			Node::Identifier { name } if !members.contains(&index) => {
				Some(tree.name(*name).to_owned())
			}
			_ => None,
		})
		.collect()
}
