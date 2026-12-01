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
}

impl SourceMap {
	pub fn new(text: &str) -> Self {
		let mut line_starts = vec![0];
		for (index, byte) in text.bytes().enumerate() {
			if byte == b'\n' {
				line_starts.push(index + 1);
			}
		}
		SourceMap { line_starts }
	}

	pub fn from_line_starts(line_starts: Vec<usize>) -> Self {
		SourceMap { line_starts }
	}

	pub fn line_col(&self, offset: usize) -> Option<(usize, usize)> {
		let line_index = match self.line_starts.binary_search(&offset) {
			Ok(index) => index,
			Err(0) => return None,
			Err(index) => index - 1,
		};
		let line_start = *self.line_starts.get(line_index)?;
		Some((line_index, offset.saturating_sub(line_start)))
	}

	pub fn span_to_line_col(&self, span: SourceSpan) -> Option<((usize, usize), (usize, usize))> {
		let start = self.line_col(span.start)?;
		let end = self.line_col(span.end)?;
		Some((start, end))
	}
}
