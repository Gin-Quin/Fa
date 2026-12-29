//! The names that a JavaScript file exports, without a parser of the language: each one is declared
//! at the start of a line.

/// What an exported function starts with.
const EXPORTS: [&str; 4] = [
	"export const ",
	"export let ",
	"export function ",
	"export async function ",
];

const EXPORT: &str = "export ";

pub(super) struct Exports<'text> {
	pub names: Vec<&'text str>,
	/// The file without the word `export`.
	pub text: String,
}

/// Reads the file, or gives the start and the length of a line that can't stay in the file of the
/// program.
pub(super) fn read(text: &str) -> Result<Exports<'_>, (usize, usize)> {
	let is_letter = |letter: char| letter.is_alphanumeric() || "_$".contains(letter);
	let mut read = Exports {
		names: Vec::new(),
		text: String::new(),
	};
	let mut code = Code::default();
	let mut start = 0;
	for line in text.split_inclusive('\n') {
		// The first character of a file can say how it is encoded.
		let mut kept = line.strip_prefix('\u{feff}').unwrap_or(line);
		let word = kept.split(|letter| !is_letter(letter)).next();
		let is_import = word == Some("import") && !kept["import".len()..].starts_with(['(', '.']);
		if code.is_plain() && (word == Some("export") || is_import) {
			let declared = EXPORTS.iter().find_map(|&start| kept.strip_prefix(start));
			let name = declared.and_then(|rest| rest.split(|letter| !is_letter(letter)).next());
			match name.filter(|name| !name.is_empty()) {
				Some(name) => read.names.push(name),
				None => return Err((start, line.trim_end().len())),
			}
			kept = &kept[EXPORT.len()..];
		}
		code.follow(kept);
		read.text.push_str(kept);
		start += line.len();
	}
	Ok(read)
}

/// What the start of a line is inside: a comment, a template, or the code of a template.
#[derive(Default)]
struct Code {
	is_comment: bool,
	is_template: bool,
	/// The braces open in the code of each template around.
	templates: Vec<usize>,
}

impl Code {
	fn is_plain(&self) -> bool {
		!self.is_comment && !self.is_template && self.templates.is_empty()
	}

	fn follow(&mut self, line: &str) {
		let mut rest = line;
		while let Some(letter) = rest.chars().next() {
			let length = if self.is_comment {
				let end = rest.find("*/");
				self.is_comment = end.is_none();
				end.map_or(rest.len(), |end| end + 2)
			} else if self.is_template {
				self.is_template = letter != '`' && !rest.starts_with("${");
				match letter {
					'\\' => escaped(rest),
					'$' if !self.is_template => {
						self.templates.push(0);
						2
					}
					_ => letter.len_utf8(),
				}
			} else if rest.starts_with("//") {
				return;
			} else if rest.starts_with("/*") {
				self.is_comment = true;
				2
			} else if "\"'".contains(letter)
				|| letter == '/' && !ends_value(&line[..line.len() - rest.len()])
			{
				quoted(rest, letter)
			} else {
				self.is_template = letter == '`';
				match (letter, self.templates.last_mut()) {
					('{', Some(braces)) => *braces += 1,
					('}', Some(0)) => {
						self.templates.pop();
						self.is_template = true;
					}
					('}', Some(braces)) => *braces -= 1,
					_ => {}
				}
				letter.len_utf8()
			};
			rest = &rest[length..];
		}
	}
}

/// A `/` divides after a value, and begins a regular expression elsewhere.
fn ends_value(code: &str) -> bool {
	let code = code.trim_end();
	code.ends_with(|letter: char| letter.is_alphanumeric() || "_$)]}\"'`".contains(letter))
		&& !code.ends_with("return")
}

/// The length of a text or of a regular expression, which ends with its line at the latest.
fn quoted(text: &str, quote: char) -> usize {
	let mut length = 1;
	let mut is_class = false;
	while let Some(letter) = text[length..].chars().next() {
		if letter == '\\' {
			length += escaped(&text[length..]);
			continue;
		}
		length += letter.len_utf8();
		if letter == quote && !is_class {
			break;
		}
		// A `/` between brackets does not end a regular expression.
		is_class = quote == '/' && (letter == '[' || is_class && letter != ']');
	}
	length
}

fn escaped(text: &str) -> usize {
	let mut letters = text.chars();
	letters.next();
	1 + letters.next().map_or(0, char::len_utf8)
}

#[cfg(test)]
mod tests {
	use super::read;

	fn names(text: &str) -> Vec<&str> {
		read(text).ok().unwrap().names
	}

	#[test]
	fn a_file_exports_the_names_that_start_a_line() {
		let text = "const own = 1;\nexport const create = () => {};\nexport function text(a) {}\n\
			// export const other = 1;\n\texport const inner = 1;\nimportant();\nimport(\"x\");\n";
		assert_eq!(names(text), ["create", "text"]);
		assert_eq!(names("\u{feff}export const create = 1;"), ["create"]);
		assert_eq!(names("export let é = 1;"), ["é"]);
	}

	#[test]
	fn the_word_leaves_the_text() {
		let read = read("\u{feff}export const a = 1;\n`\nexport const b`").ok();
		assert_eq!(read.unwrap().text, "const a = 1;\n`\nexport const b`");
	}

	#[test]
	fn a_comment_and_a_template_export_nothing() {
		for text in [
			"/* an example:\nexport const create = 1;\nimport x\n*/",
			"/** `it's` */ /*\nexport const create = 1;\n*/",
			"const text = `\nexport const create = ${name}\nexport const other`;",
			"const text = `${{ a: `${1}` }}\nexport const create`;",
			"const text = `${[1].map((a) => {\nexport const create = 1;\n})}`;",
		] {
			let text = format!("{text}\nexport const last = 1;\n");
			assert_eq!(names(&text), ["last"], "{text}");
		}
	}

	#[test]
	fn a_quote_inside_a_text_opens_nothing() {
		for text in [
			"const quotes = /[/`\"]/g, slash = \"/*\", tick = '`\\'`';",
			"const half = width / 2; // it's `half`",
			"return /`/.test(text) ? a[0] / 2 : \"\\\\\";",
			"const end = \"`\\",
		] {
			let text = format!("{text}\nexport const last = 1;\n");
			assert_eq!(names(&text), ["last"], "{text}");
		}
	}

	#[test]
	fn a_line_that_needs_another_file_is_found() {
		for line in [
			"import x from \"y\";",
			"import{x} from \"y\";",
			"import \"y\";",
			"export { x };",
			"export default 1;",
			"export * from \"y\";",
		] {
			let text = format!("let a;\n{line}\n");
			assert_eq!(read(&text).err(), Some((7, line.len())), "{line}");
		}
	}
}
