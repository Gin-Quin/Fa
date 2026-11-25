//! Diagnostics: plain data, converted to LSP types by the language server.

#[macro_use]
pub mod codes;

use std::fmt::Write;

use crate::ids::FileId;

/// How serious a diagnostic is.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Ord, PartialOrd, Debug)]
pub enum Severity {
	/// The program is rejected.
	Error,
	/// The program is accepted, but probably not what was meant.
	Warning,
	/// A suggestion; never fails a build or a test case.
	Hint,
}

impl Severity {
	/// The lowercase name, as written in test annotations.
	pub fn name(self) -> &'static str {
		match self {
			Severity::Error => "error",
			Severity::Warning => "warning",
			Severity::Hint => "hint",
		}
	}
}

/// A registered diagnostic code (see [`codes`]).
#[derive(Debug)]
pub struct CodeInfo {
	/// The canonical code, for example `E-NUM-10`.
	pub id: &'static str,
	/// The codes under which other briefs name the same condition.
	pub aliases: &'static [&'static str],
	/// The severity of every diagnostic with this code.
	pub severity: Severity,
	/// The condition, in a few words.
	pub summary: &'static str,
}

/// A diagnostic code: a reference into the registry, compared by identity.
pub type Code = &'static CodeInfo;

impl PartialEq for CodeInfo {
	fn eq(&self, other: &Self) -> bool {
		std::ptr::eq(self, other)
	}
}

impl Eq for CodeInfo {}

impl CodeInfo {
	/// Whether `name` is this code or one of its aliases.
	pub fn is_named(&self, name: &str) -> bool {
		self.id == name || self.aliases.contains(&name)
	}
}

/// A byte range of a source text.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Ord, PartialOrd, Debug, Default)]
pub struct SourceSpan {
	/// Offset of the first byte.
	pub start: u32,
	/// Offset after the last byte.
	pub end: u32,
}

impl SourceSpan {
	/// The span `start..end`.
	pub fn new(start: u32, end: u32) -> Self {
		Self { start, end }
	}

	/// Whether `offset` is inside the span (the end included, for a cursor after a name).
	pub fn contains(self, offset: u32) -> bool {
		self.start <= offset && offset <= self.end
	}
}

/// A span in a file.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Ord, PartialOrd, Debug)]
pub struct Location {
	/// The file.
	pub file: FileId,
	/// The span in the file's text.
	pub span: SourceSpan,
}

/// One edit of a fix: a span of the file and the text that replaces it (an
/// empty span inserts). Every edit of a fix applies to the original text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEdit {
	pub location: Location,
	pub replacement: String,
}

/// A correction that is certainly what the programmer meant, applied without
/// a choice: by `fa check --fix` and as an editor's quick fix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
	pub title: String,
	pub edits: Vec<TextEdit>,
}

/// A diagnostic: a code, a message written to be acted upon, and related spans.
#[derive(Clone, Debug)]
pub struct Diagnostic {
	/// Copied from the code, so that sorting and filtering don't dereference it.
	pub severity: Severity,
	/// The registered code.
	pub code: Code,
	/// The message: names the construct, the types involved and the fix.
	pub message: String,
	/// The primary span.
	pub location: Location,
	/// Secondary spans with their notes (the declaration, the invalidating call…).
	pub related: Vec<(Location, String)>,
	/// The corrections that can be applied without a choice.
	pub fixes: Vec<Fix>,
}

impl Diagnostic {
	/// Moves the diagnostic to another file id (the same file in another
	/// session): its location and the related locations in the same file.
	pub fn set_file(&mut self, file: crate::ids::FileId) {
		let old = self.location.file;
		self.location.file = file;
		for edit in self.fixes.iter_mut().flat_map(|fix| &mut fix.edits) {
			if edit.location.file == old {
				edit.location.file = file;
			}
		}
		for (location, _) in &mut self.related {
			if location.file == old {
				location.file = file;
			}
		}
	}

	/// A diagnostic with the severity of its code.
	pub fn new(code: Code, location: Location, message: impl Into<String>) -> Self {
		Self {
			severity: code.severity,
			code,
			message: message.into(),
			location,
			related: Vec::new(),
			fixes: Vec::new(),
		}
	}

	/// Adds a related span.
	pub fn with_related(mut self, location: Location, note: impl Into<String>) -> Self {
		self.related.push((location, note.into()));
		self
	}

	/// Adds a correction that can be applied without a choice.
	pub fn with_fix(mut self, fix: Fix) -> Self {
		self.fixes.push(fix);
		self
	}

	/// The fixes that edit only the file of the diagnostic: the ones the
	/// tools apply (a fix of several files isn't offered yet).
	pub fn local_fixes(&self) -> impl Iterator<Item = &Fix> {
		self.fixes.iter().filter(|fix| {
			fix.edits
				.iter()
				.all(|edit| edit.location.file == self.location.file)
		})
	}

	/// The order of the output: file, then span, then code.
	pub fn sort_key(&self) -> (Location, &'static str) {
		(self.location, self.code.id)
	}
}

/// Sorts diagnostics by location then code, keeping the order of equal ones.
pub fn sort(diagnostics: &mut [Diagnostic]) {
	diagnostics.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
}

/// Applies the fixes of diagnostics of one file to its text, in their order,
/// and counts the fixes applied. A fix is applied whole or not at all: a fix
/// with an edit that isn't a span of the text (out of it, or cutting a
/// character), or that overlaps another edit of the fix or an edit already
/// taken, or starts at the same offset (two insertions there have no order),
/// is left for the next run. The result is assembled in one pass.
pub fn apply_fixes<'a>(
	text: &str,
	diagnostics: impl IntoIterator<Item = &'a Diagnostic>,
) -> (String, usize) {
	// the edits taken, by start: (end, replacement)
	let mut taken: std::collections::BTreeMap<u32, (u32, &str)> = Default::default();
	let mut applied = 0;
	for fix in diagnostics.into_iter().flat_map(Diagnostic::local_fixes) {
		let mut spans: Vec<SourceSpan> = fix.edits.iter().map(|edit| edit.location.span).collect();
		spans.sort_by_key(|span| span.start);
		let valid = spans.iter().all(|span| is_span_of(text, *span));
		let disjoint = spans.windows(2).all(|pair| !overlap(pair[0], pair[1]));
		if valid && disjoint && !spans.iter().any(|span| conflicts(&taken, *span)) {
			for edit in &fix.edits {
				let span = edit.location.span;
				taken.insert(span.start, (span.end, &edit.replacement));
			}
			applied += 1;
		}
	}
	let mut result = String::with_capacity(text.len());
	let mut copied = 0;
	for (&start, &(end, replacement)) in &taken {
		result.push_str(&text[copied..start as usize]);
		result.push_str(replacement);
		copied = end as usize;
	}
	result.push_str(&text[copied..]);
	(result, applied)
}

/// Whether a span is a span of the text: in it, on character boundaries.
fn is_span_of(text: &str, span: SourceSpan) -> bool {
	span.start <= span.end
		&& text.is_char_boundary(span.start as usize)
		&& text.is_char_boundary(span.end as usize)
}

/// Whether two spans can't both be edited, the first starting first or
/// at the same offset: they share text, or start at the same offset.
fn overlap(first: SourceSpan, second: SourceSpan) -> bool {
	first.start == second.start || second.start < first.end
}

/// Whether a span can't be edited with the edits taken: one starts in it
/// (or at its offset), or the one before it reaches into it.
fn conflicts(taken: &std::collections::BTreeMap<u32, (u32, &str)>, span: SourceSpan) -> bool {
	let reach = span.end.max(span.start + 1);
	taken.range(span.start..reach).next().is_some()
		|| taken
			.range(..span.start)
			.next_back()
			.is_some_and(|(_, &(end, _))| end > span.start)
}

/// Line starts of a text, to turn offsets into 1-based lines and columns.
#[derive(Clone, Debug)]
pub struct LineIndex {
	starts: Vec<u32>,
}

impl LineIndex {
	/// The line starts of `text`.
	pub fn new(text: &str) -> Self {
		let mut starts = vec![0];
		starts.extend(
			text.bytes()
				.enumerate()
				.filter(|&(_, byte)| byte == b'\n')
				.map(|(index, _)| index as u32 + 1),
		);
		Self { starts }
	}

	/// The 1-based line and column (in bytes) of an offset.
	pub fn line_column(&self, offset: u32) -> (u32, u32) {
		let line = self.starts.partition_point(|&start| start <= offset) - 1;
		(line as u32 + 1, offset - self.starts[line] + 1)
	}

	/// The 1-based line of an offset.
	pub fn line(&self, offset: u32) -> u32 {
		self.line_column(offset).0
	}
}

/// A file's text, prepared for rendering its diagnostics on the command line.
pub struct SourceView<'t> {
	/// The path printed before the position.
	pub path: &'t str,
	/// The text of the file.
	pub text: &'t str,
	lines: LineIndex,
}

impl<'t> SourceView<'t> {
	/// Prepares a file's text.
	pub fn new(path: &'t str, text: &'t str) -> Self {
		Self {
			path,
			text,
			lines: LineIndex::new(text),
		}
	}

	/// The 1-based line and column of an offset, the column counted in
	/// characters (Unicode scalar values), as editors show it.
	pub fn position(&self, offset: u32) -> (u32, u32) {
		let offset = (offset as usize).min(self.text.len()) as u32;
		let (line, _) = self.lines.line_column(offset);
		let start = self.lines.starts[line as usize - 1] as usize;
		let end = floor_char_boundary(self.text, offset as usize);
		(line, self.text[start..end].chars().count() as u32 + 1)
	}

	/// The text of a 1-based line, without its line break.
	pub fn line_text(&self, line: u32) -> &'t str {
		let start = self.lines.starts[line as usize - 1] as usize;
		let end = self
			.lines
			.starts
			.get(line as usize)
			.map_or(self.text.len(), |&next| next as usize);
		self.text[start..end].trim_end_matches(['\n', '\r'])
	}
}

/// The largest char boundary of `text` at or before `index`.
fn floor_char_boundary(text: &str, mut index: usize) -> usize {
	while index > 0 && !text.is_char_boundary(index) {
		index -= 1;
	}
	index
}

/// Renders a diagnostic for the command line (`fa check`):
///
/// ```text
/// main.fa:2:15: error[E-NUM-10]: 200 doesn't fit in an `Int8`
///   2 | let e: Int8 = 100 + 100
///     |               ^^^^^^^^^
///   note: declared here (main.fa:1:5)
/// ```
///
/// The caret line keeps the tabs of the source line, so it stays aligned;
/// a span over several lines is underlined to the end of its first line.
pub fn render(diagnostic: &Diagnostic, source: &SourceView) -> String {
	let mut out = String::new();
	let span = diagnostic.location.span;
	let (line, column) = source.position(span.start);
	let _ = writeln!(
		out,
		"{}:{line}:{column}: {}[{}]: {}",
		source.path,
		diagnostic.severity.name(),
		diagnostic.code.id,
		diagnostic.message
	);
	let text = source.line_text(line);
	let number = line.to_string();
	let gutter = " ".repeat(number.len());
	let _ = writeln!(out, "  {number} | {text}");
	let line_start = source.lines.starts[line as usize - 1] as usize;
	let start = floor_char_boundary(source.text, span.start as usize).max(line_start);
	let end = floor_char_boundary(
		source.text,
		(span.end as usize).min(line_start + text.len()),
	);
	let before: String = source.text[line_start..start.min(line_start + text.len())]
		.chars()
		.map(|c| if c == '\t' { '\t' } else { ' ' })
		.collect();
	let width = source.text[start.min(end)..end].chars().count().max(1);
	let _ = writeln!(out, "  {gutter} | {before}{}", "^".repeat(width));
	for (location, note) in &diagnostic.related {
		if location.file == diagnostic.location.file {
			let (line, column) = source.position(location.span.start);
			let _ = writeln!(out, "  note: {note} ({}:{line}:{column})", source.path);
		} else {
			let _ = writeln!(out, "  note: {note}");
		}
	}
	out
}

/// Renders the diagnostics of a file, then a summary line
/// (`2 errors, 1 warning`); hints are left out. Empty when there is nothing
/// to report.
pub fn render_all(diagnostics: &[Diagnostic], source: &SourceView) -> String {
	let mut out = String::new();
	let (mut errors, mut warnings) = (0, 0);
	for diagnostic in diagnostics {
		match diagnostic.severity {
			Severity::Error => errors += 1,
			Severity::Warning => warnings += 1,
			Severity::Hint => continue,
		}
		out.push_str(&render(diagnostic, source));
		out.push('\n');
	}
	if errors + warnings > 0 {
		let plural = |count: usize, word: &str| {
			format!("{count} {word}{}", if count == 1 { "" } else { "s" })
		};
		let summary = match (errors, warnings) {
			(0, _) => plural(warnings, "warning"),
			(_, 0) => plural(errors, "error"),
			_ => format!(
				"{}, {}",
				plural(errors, "error"),
				plural(warnings, "warning")
			),
		};
		let _ = writeln!(out, "{summary}");
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	fn location(start: u32) -> Location {
		Location {
			file: FileId(0),
			span: SourceSpan::new(start, start + 1),
		}
	}

	/// A diagnostic with one fix: `text` in place of `start..end`.
	fn fixable(start: u32, end: u32, text: &str) -> Diagnostic {
		let edit = TextEdit {
			location: Location {
				file: FileId(0),
				span: SourceSpan::new(start, end),
			},
			replacement: text.to_string(),
		};
		Diagnostic::new(&codes::values::E_ERR_8, location(0), "x").with_fix(Fix {
			title: text.to_string(),
			edits: vec![edit],
		})
	}

	#[test]
	fn fixes_apply_from_the_end_and_skip_overlapping_edits() {
		let text = "abcdef";
		let diagnostics = [fixable(1, 1, "X"), fixable(3, 5, "Y"), fixable(5, 5, "Z")];
		assert_eq!(apply_fixes(text, &diagnostics), ("aXbcYZf".to_string(), 3));
		// the second overlaps the first, the third starts where the first does
		let diagnostics = [fixable(1, 4, "X"), fixable(3, 5, "Y"), fixable(1, 1, "Z")];
		assert_eq!(apply_fixes(text, &diagnostics), ("aXef".to_string(), 1));
		// a fix whose own edits overlap, or with a span out of the text
		let mut own = fixable(1, 5, "");
		own.fixes[0]
			.edits
			.push(fixable(3, 6, "").fixes[0].edits[0].clone());
		let outside = fixable(4, 9, "X");
		assert_eq!(apply_fixes(text, [&own, &outside]), (text.to_string(), 0));
		let accented = fixable(1, 2, "X");
		assert_eq!(apply_fixes("é", [&accented]), ("é".to_string(), 0));
		// a fix that edits another file is not applied
		let mut other = fixable(0, 0, "X");
		other.fixes[0].edits[0].location.file = FileId(1);
		assert_eq!(apply_fixes(text, [&other]), (text.to_string(), 0));
	}

	#[test]
	fn the_fix_of_a_try_after_await_leaves_no_diagnostic() {
		let text = "async function one = (): Integer throws ParseError => try Integer.parse(\"1\")\n\
			function add = (a: Integer, b: Integer) => a + b\n\
			async function main = (): Integer throws ParseError => add(await try one(), await (try one()))\n";
		let (session, file) = crate::analyze_source(text);
		let diagnostics = session.diagnostics(file);
		assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
		let (fixed, applied) = apply_fixes(text, diagnostics);
		assert_eq!(applied, 2);
		assert!(
			fixed.ends_with("add(try await one(), try await (one()))\n"),
			"{fixed}"
		);
		let (session, file) = crate::analyze_source(&fixed);
		assert!(
			session.diagnostics(file).is_empty(),
			"{:?}",
			session.diagnostics(file)
		);
	}

	/// The text of `body` (the body of an async function) after the fixes,
	/// `None` when no diagnostic has one.
	fn fixed_body(body: &str) -> Option<String> {
		let prefix = "async function one = (): Integer throws ParseError => try Integer.parse(\"1\")\n\
			async function total = (): Integer throws ParseError => ";
		let text = format!("{prefix}{body}\n");
		let (session, file) = crate::analyze_source(&text);
		let diagnostics = session.diagnostics(file);
		assert!(
			diagnostics
				.iter()
				.any(|diagnostic| diagnostic.code.id == "E-ERR-8"),
			"{body:?}"
		);
		let (fixed, applied) = apply_fixes(&text, diagnostics);
		(applied > 0).then(|| fixed[prefix.len()..fixed.len() - 1].to_string())
	}

	/// The fix of `E-ERR-8` removes the keyword and at most its horizontal
	/// space: comments, line breaks and indentation stay.
	#[test]
	fn the_fix_of_a_try_after_await_keeps_comments_and_lines() {
		let cases = [
			("await try one()", "try await one()"),
			(
				"await try -- keep me\n\tone()",
				"try await -- keep me\n\tone()",
			),
			(
				"await try --- keep me --- one()",
				"try await --- keep me --- one()",
			),
			("await try\n\tone()", "try await\n\tone()"),
			("await try\r\n\tone()", "try await\r\n\tone()"),
			(
				"await -- before\n\ttry one()",
				"try await -- before\n\tone()",
			),
			(
				"await (\n\ttry -- after\n\tone())",
				"try await (\n\t-- after\n\tone())",
			),
		];
		for (body, expected) in cases {
			assert_eq!(fixed_body(body).as_deref(), Some(expected), "{body:?}");
		}
	}

	/// No fix where moving `try` is a choice (a `catch` may handle the
	/// error instead), nor for nested pairs, which one swap doesn't order.
	#[test]
	fn the_fix_of_a_try_after_await_is_only_offered_when_certain() {
		assert_eq!(fixed_body("await try one() catch _error => 9"), None);
		assert_eq!(fixed_body("await try await try one()"), None);
		assert_eq!(fixed_body("await try (await try one())"), None);
		assert_eq!(fixed_body("await try await one()"), None);
	}

	/// No fix when the awaited call's result is or may be a task: a task
	/// factory (plain or `async`), and a generic `async` function whose
	/// result is inferred as one (`try await` would give the task).
	#[test]
	fn the_fix_of_a_try_after_await_reads_what_is_awaited() {
		let factory = |modifier: &str| {
			format!(
				"{modifier}function outer = (): Task<Integer> throws ParseError => {{\n\
				\tlet _n = try Integer.parse(\"9\")\n\tstart do {{ 7 }}\n}}\n\
				async function total = (): Integer throws ParseError | Cancelled => await try outer()\n"
			)
		};
		let generic = "async function outer = <Value>(value: Value): Value throws ParseError => {\n\
			\tlet _number = try Integer.parse(\"9\")\n\tvalue\n}\n\
			async function total = (): Integer throws ParseError | Cancelled => {\n\
			\tlet result = await try outer(start do { 7 })\n\tresult\n}\n";
		for text in [factory(""), factory("async "), generic.to_string()] {
			let (session, file) = crate::analyze_source(&text);
			let diagnostics = session.diagnostics(file);
			assert!(
				diagnostics
					.iter()
					.any(|diagnostic| diagnostic.code.id == "E-ERR-8"),
				"{diagnostics:?}"
			);
			assert_eq!(apply_fixes(&text, diagnostics).1, 0, "{text}");
		}
	}

	#[test]
	fn line_index_finds_lines_and_columns() {
		let lines = LineIndex::new("let a = 1\nlet b = 2\n\nx");
		assert_eq!(lines.line_column(0), (1, 1));
		assert_eq!(lines.line_column(4), (1, 5));
		assert_eq!(lines.line_column(10), (2, 1));
		assert_eq!(lines.line_column(20), (3, 1));
		assert_eq!(lines.line_column(21), (4, 1));
	}

	#[test]
	fn diagnostics_sort_by_location_then_code() {
		let mut diagnostics = vec![
			Diagnostic::new(&codes::values::E_NUM_10, location(8), "b"),
			Diagnostic::new(&codes::values::E_DECL_1, location(8), "a"),
			Diagnostic::new(&codes::values::E_NUM_10, location(2), "c"),
		];
		sort(&mut diagnostics);
		let order: Vec<_> = diagnostics.iter().map(|d| d.message.as_str()).collect();
		assert_eq!(order, ["c", "a", "b"]);
	}

	#[test]
	fn rendering_names_file_position_code_line_and_caret() {
		let text = "let x = 1\nlet e: Int8 = 100 + 100\n";
		let diagnostic = Diagnostic::new(
			&codes::values::E_NUM_10,
			Location {
				file: FileId(0),
				span: SourceSpan::new(24, 33),
			},
			"200 doesn't fit in an `Int8`",
		)
		.with_related(location(4), "declared here");
		let rendered = render(&diagnostic, &SourceView::new("main.fa", text));
		assert_eq!(
			rendered,
			concat!(
				"main.fa:2:15: error[E-NUM-10]: 200 doesn't fit in an `Int8`\n",
				"  2 | let e: Int8 = 100 + 100\n",
				"    |               ^^^^^^^^^\n",
				"  note: declared here (main.fa:1:5)\n"
			)
		);
	}

	#[test]
	fn rendering_keeps_tabs_and_counts_characters() {
		let text = "do {\n\tlet é = \"x\"\n}";
		let start = text.find('é').unwrap() as u32;
		let diagnostic = Diagnostic::new(
			&codes::values::E_LEX_2,
			Location {
				file: FileId(0),
				span: SourceSpan::new(start, start + 2),
			},
			"ASCII only",
		);
		let source = SourceView::new("a.fa", text);
		assert_eq!(source.position(start + 2), (2, 7));
		let rendered = render(&diagnostic, &source);
		assert_eq!(
			rendered,
			"a.fa:2:6: error[E-LEX-2]: ASCII only\n  2 | \tlet é = \"x\"\n    | \t    ^\n"
		);
		// an empty span still gets a caret, a span over lines stops at the line end
		let empty = Diagnostic::new(&codes::values::E_LEX_6, location(0), "x");
		let empty = Diagnostic {
			location: Location {
				file: FileId(0),
				span: SourceSpan::new(3, 3),
			},
			..empty
		};
		assert!(render(&empty, &source).ends_with("  1 | do {\n    |    ^\n"));
		let long = Diagnostic {
			location: Location {
				file: FileId(0),
				span: SourceSpan::new(3, text.len() as u32),
			},
			..empty
		};
		assert!(render(&long, &source).ends_with("    |    ^\n"));
	}

	#[test]
	fn rendering_all_ends_with_a_summary() {
		let text = "let a = 1\n";
		let source = SourceView::new("main.fa", text);
		assert_eq!(render_all(&[], &source), "");
		let error = Diagnostic::new(&codes::values::E_NUM_10, location(0), "e");
		let warning = Diagnostic::new(&codes::values::W_BOOL_1, location(4), "w");
		let rendered = render_all(&[error.clone(), warning, error], &source);
		assert!(rendered.ends_with("\n2 errors, 1 warning\n"), "{rendered}");
		assert_eq!(rendered.matches("main.fa:1:").count(), 3);
	}

	#[test]
	fn codes_compare_by_identity() {
		assert_eq!(&codes::values::E_NUM_10, &codes::values::E_NUM_10);
		assert_ne!(&codes::values::E_NUM_10, &codes::values::E_NUM_11);
		assert!(codes::values::E_ERR_3.is_named("EF015"));
	}
}
