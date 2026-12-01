//! The notation of the Fa fixtures (`-- prints:`, `-- file:` …), shared by the harnesses
//! that read it: the analyzer's cases, the end-to-end tests of the `fa` command and of the
//! LLVM backend, and a few JavaScript backend tests, which include this file with `#[path]`.
//! Only the mechanics are here; each harness decides which annotations it reads and how.

#![allow(dead_code, reason = "each harness uses a part of the notation")]

/// The start of the comment of a line (`--` outside a string).
pub fn find_comment(line: &str) -> Option<usize> {
	let bytes = line.as_bytes();
	let mut in_string = false;
	let mut index = 0;
	while index + 1 < bytes.len() {
		match bytes[index] {
			b'\\' if in_string => index += 1,
			b'"' => in_string = !in_string,
			b'-' if !in_string && bytes[index + 1] == b'-' => return Some(index),
			_ => {}
		}
		index += 1;
	}
	None
}

/// The text after the first `marker` of a line (`-- exit:`), wherever it is, even in a string.
pub fn after<'a>(line: &'a str, marker: &str) -> Option<&'a str> {
	line.find(marker).map(|index| &line[index + marker.len()..])
}

/// The lines of a `prints:` annotation, given the text after its colon: `<TAB>` is a tab,
/// `"text"` is `text`, and `"text" ×3` is three lines `text` (the notation of the briefs).
pub fn printed_lines(printed: &str, lines: &mut Vec<String>) {
	let printed = printed.strip_prefix(' ').unwrap_or(printed).trim_end();
	let printed = printed.replace("<TAB>", "\t");
	let repeated = printed.rsplit_once(" ×").and_then(|(line, count)| {
		let count: usize = count.parse().ok()?;
		let line = line.strip_prefix('"')?.strip_suffix('"')?;
		Some((line, count))
	});
	if let Some((line, count)) = repeated {
		lines.extend(std::iter::repeat_n(line.to_string(), count));
		return;
	}
	match printed
		.strip_prefix('"')
		.and_then(|line| line.strip_suffix('"'))
	{
		Some(line) if !line.contains('"') => lines.push(line.to_string()),
		_ => lines.push(printed),
	}
}

/// The `-- file: path` sections of a multi-file fixture, as `(path, text)`; the lines before
/// the first section belong to none. Empty for a program of one file.
pub fn file_sections(text: &str) -> Vec<(String, String)> {
	let mut files: Vec<(String, String)> = Vec::new();
	for line in text.lines() {
		if let Some(path) = line.trim_start().strip_prefix("-- file:") {
			files.push((path.trim().to_string(), String::new()));
		} else if let Some((_, file)) = files.last_mut() {
			file.push_str(line);
			file.push('\n');
		}
	}
	files
}
