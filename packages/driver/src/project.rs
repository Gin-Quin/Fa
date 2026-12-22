//! Collect the sources visible from a program. The codebase owns folder
//! lookup, the parser owns locations and the checker owns name resolution.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

use fa_codebase_parser::{Codebase, FileKind, Layout, SourceFile};

use crate::{Compilation, InternalError, Target, finish};

pub struct Project {
	codebase: Codebase,
	entry: usize,
	sources: Vec<(String, String)>,
}

impl Project {
	/// Load a standalone entry and the modules that it can mention.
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
		resolve: impl Fn(&SourceFile) -> std::path::PathBuf,
	) -> io::Result<Self> {
		let mut sources = Vec::with_capacity(codebase.files.len());
		for file in &codebase.files {
			let path = resolve(file);
			sources.push((
				path.to_string_lossy().into_owned(),
				fs::read_to_string(path)?,
			));
		}
		Ok(Self {
			codebase,
			entry,
			sources,
		})
	}

	pub fn compile(
		&self,
		target: Target,
		overflow_checks: bool,
	) -> Result<Compilation, InternalError> {
		let (file, source) = &self.sources[self.entry];
		if self.codebase.layout == Layout::Standalone && self.sources.len() == 1 {
			return crate::compile_with_overflow_checks(source, file, target, overflow_checks);
		}
		let inputs: Vec<_> = self
			.sources
			.iter()
			.map(|(name, text)| (name.as_str(), text.as_str()))
			.collect();
		let files = fa_parser::parse_files(&inputs);
		let checked = (!files.tree.has_errors())
			.then(|| fa_checker::check_modules(&files, &self.codebase, self.entry, target));
		let evaluating = matches!(
			self.codebase.files[self.entry].kind,
			FileKind::Configuration(_)
		);
		finish(files.tree, checked, file, overflow_checks, evaluating)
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
