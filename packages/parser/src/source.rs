use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceSpan {
	pub start: usize,
	pub end: usize,
}

impl SourceSpan {
	pub fn new(start: usize, end: usize) -> Self {
		SourceSpan { start, end }
	}
}

#[derive(Debug, Clone)]
pub struct SourceMap {
	pub line_starts: Vec<usize>,
	/// The offset of each byte that continues a character of several bytes, in order.
	continuations: Vec<usize>,
	/// Start offset, first line in the shared text and file name.
	files: Vec<(usize, usize, String)>,
}

impl SourceMap {
	pub fn new(text: &str) -> Self {
		let mut line_starts = vec![0];
		let mut continuations = Vec::new();
		for (index, byte) in text.bytes().enumerate() {
			if byte == b'\n' {
				line_starts.push(index + 1);
			} else if byte & 0b1100_0000 == 0b1000_0000 {
				continuations.push(index);
			}
		}
		SourceMap {
			line_starts,
			continuations,
			files: Vec::new(),
		}
	}

	pub(crate) fn add_file(&mut self, start: usize, file: &str) {
		let (line, _) = self.line_col(start).unwrap_or_default();
		self.files.push((start, line, file.to_owned()));
	}

	/// The name of a file, empty for a single source.
	pub fn file_name(&self, file: usize) -> &str {
		self.files.get(file).map_or("", |(_, _, name)| name)
	}

	/// How many files the text holds.
	pub fn file_count(&self) -> usize {
		self.files.len().max(1)
	}

	/// The file containing a byte offset. A single source is always file zero.
	pub fn file_index(&self, offset: usize) -> usize {
		self.files
			.partition_point(|(start, _, _)| *start <= offset)
			.saturating_sub(1)
	}

	/// The offsets of a file, the last one without end. A single source is file zero.
	pub fn file_range(&self, file: usize) -> Range<usize> {
		let start = |file: usize| self.files.get(file).map(|(start, _, _)| *start);
		start(file).unwrap_or(0)..start(file + 1).unwrap_or(usize::MAX)
	}

	/// The file and the zero-based line and character column within it.
	pub fn file_position<'a>(&'a self, single: &'a str, offset: usize) -> (&'a str, usize, usize) {
		let (line, column) = self.line_col(offset).unwrap_or_default();
		match self.files.get(self.file_index(offset)) {
			Some((_, first, name)) => (name, line - first, column),
			None => (single, line, column),
		}
	}

	/// The line and the column of a byte offset, both counted from 0. A column counts
	/// characters: a letter with an accent is one column, whatever its number of bytes.
	pub fn line_col(&self, offset: usize) -> Option<(usize, usize)> {
		let line_index = match self.line_starts.binary_search(&offset) {
			Ok(index) => index,
			Err(0) => return None,
			Err(index) => index - 1,
		};
		let line_start = *self.line_starts.get(line_index)?;
		let continuations_before =
			|offset: usize| self.continuations.partition_point(|&byte| byte < offset);
		let continuations = continuations_before(offset) - continuations_before(line_start);
		Some((line_index, offset - line_start - continuations))
	}

	pub fn span_to_line_col(&self, span: SourceSpan) -> Option<((usize, usize), (usize, usize))> {
		let start = self.line_col(span.start)?;
		let end = self.line_col(span.end)?;
		Some((start, end))
	}
}
