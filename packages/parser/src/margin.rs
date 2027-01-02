//! The margin of a text of several lines (values/strings.md): a closing quote alone on its line
//! tells where the lines start, and the indentation before it is not part of the text.

use crate::tokenize::find_interpolation_end;

const BLANKS: [char; 2] = [' ', '\t'];

/// A text whose opening quote ends its line and whose closing quote starts its own.
pub struct Margin<'source> {
	source: &'source str,
	/// What each line of the source starts with, as before the closing quote.
	indentation: &'source str,
	/// The start of the first line, after the line break that follows the opening quote.
	pub start: usize,
	/// The end of the last line, before the line break that precedes the closing quote. It is
	/// before `start` when there is no line between the quotes.
	pub end: usize,
}

impl<'source> Margin<'source> {
	/// The margin of the text written between two positions, its quotes included.
	pub fn of(source: &'source str, start: usize, end: usize) -> Option<Self> {
		let contents = source.get(start + 1..end)?.strip_suffix('"')?;
		let first = contents.trim_start_matches(BLANKS);
		let lines = first.strip_prefix("\r\n").or(first.strip_prefix('\n'))?;
		let (before, indentation) = contents.rsplit_once('\n')?;
		if !indentation.trim_start_matches(BLANKS).is_empty() {
			return None;
		}
		Some(Margin {
			source,
			indentation,
			start: end - 1 - lines.len(),
			end: start + 1 + before.strip_suffix('\r').unwrap_or(before).len(),
		})
	}

	/// Where the text of the line that starts at a position does: after the margin, or at the end
	/// of a line of spaces and tabs that is shorter. An error holds where a line without the whole
	/// margin writes something.
	pub(crate) fn skip(&self, start: usize) -> Result<usize, usize> {
		let line = self.source.get(start..self.end).unwrap_or("");
		if line.starts_with(self.indentation) {
			return Ok(start + self.indentation.len());
		}
		let written = line.trim_start_matches(BLANKS);
		let position = start + line.len() - written.len();
		if written.is_empty() || written.starts_with('\n') || written.starts_with("\r\n") {
			Ok(position)
		} else {
			Err(position)
		}
	}

	/// The lines of a valid text as written, without their margin. The code between the braces of
	/// an interpolation belongs to the line where it opens, with its line breaks.
	pub fn lines(&self) -> Vec<&'source str> {
		let bytes = self.source.as_bytes();
		let mut lines = Vec::new();
		let mut next = self.start;
		while next <= self.end {
			let start = self.skip(next).unwrap_or(next);
			let mut index = start;
			while index < self.end && bytes[index] != b'\n' {
				index = match (bytes[index], bytes.get(index + 1)) {
					(b'\\', _) | (b'{', Some(b'{')) => index + 2,
					(b'{', _) => {
						find_interpolation_end(bytes, index + 1, self.end).unwrap_or(self.end)
					}
					_ => index + 1,
				};
			}
			lines.push(&self.source[start..index]);
			next = index + 1;
		}
		lines
	}
}
