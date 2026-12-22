//! Collect the sources visible from a program. The codebase owns folder
//! lookup, the parser owns locations and the checker owns name resolution.

use std::fs;
use std::io;
use std::path::Path;

use fa_codebase_parser::Codebase;

use crate::{Compilation, InternalError, Target, finish};

pub struct Project {
	codebase: Codebase,
	entry: usize,
	sources: Vec<(String, String)>,
}

impl Project {
	/// Load a standalone entry and the modules that it can mention.
	pub fn standalone(path: &Path) -> io::Result<Self> {
		let (codebase, entry) = Codebase::scan_standalone_reached(path)?;
		let directory = path.parent().unwrap_or(Path::new(""));
		let mut sources = Vec::with_capacity(codebase.files.len());
		for file in &codebase.files {
			let path = directory.join(&file.path);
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
		if self.sources.len() == 1 {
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
		finish(files.tree, checked, file, overflow_checks)
	}
}
