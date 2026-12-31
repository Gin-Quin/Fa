//! Print the tokens, the comments, the problems and the tree of files, in the text that
//! `compiler/packages/comparison` prints too: the two parsers agree when the outputs are equal.
//! `cargo run -p fa-parser --example dump_tree -- <file>...`

use std::fmt::Write;

use fa_parser::tokenize::tokenize;
use fa_parser::tokens::TokenKind;
use fa_parser::{Node, parse};

fn main() {
	for path in std::env::args().skip(1) {
		let source = std::fs::read_to_string(&path).expect("the file should be readable");
		print!("{}", dump(&path, &source).expect("a string takes any text"));
	}
}

fn dump(path: &str, source: &str) -> Result<String, std::fmt::Error> {
	let mut output = format!("file {path}\n");
	for token in tokenize(source) {
		let kind = match token.kind {
			// `Error` is a word of Fa
			TokenKind::Error => String::from("ErrorType"),
			kind => format!("{kind:?}"),
		};
		writeln!(output, "token {kind} {}..{}", token.start, token.end)?;
	}
	let tree = parse(source);
	for comment in &tree.comments {
		writeln!(output, "comment {}..{}", comment.start, comment.end)?;
	}
	for diagnostic in &tree.diagnostics {
		let code = diagnostic.code.unwrap_or("none");
		let span = diagnostic.span;
		writeln!(output, "problem {code} {}..{}", span.start, span.end)?;
		writeln!(output, "{}", diagnostic.display(&tree.source_map))?;
		for (span, message) in &diagnostic.related {
			writeln!(output, "related {}..{} {message}", span.start, span.end)?;
		}
	}
	writeln!(output, "root {}", tree.root)?;
	for (index, node) in tree.nodes.iter().enumerate() {
		let span = tree.span(index);
		write!(output, "{index} {}..{} ", span.start, span.end)?;
		match node {
			Node::ArrowFunction { signature, body } => {
				let signature = fa_text(source, &format!("{signature:?}"));
				writeln!(output, "{signature} => {body}")?;
			}
			Node::Number(value) => writeln!(output, "Node.Number({})", number(*value))?,
			Node::Error => writeln!(output, "Node.ErrorType")?,
			_ => writeln!(output, "Node.{}", fa_text(source, &format!("{node:?}")))?,
		}
		let children: Vec<usize> = node.children().collect();
		writeln!(output, "\tchildren {children:?}")?;
		if let Some(documentation) = tree.documentation(index) {
			writeln!(output, "\tdocumentation {documentation}")?;
		}
	}
	Ok(output)
}

/// The text of a value in Fa, from its text in Rust: `Let { name: Name { start: 4, end: 5 },
/// expression: Some(2) }` gives `Let { name = { start = 4, end = 5, text = "a" }, expression = 2 }`.
fn fa_text(source: &str, debug: &str) -> String {
	let mut writer = FaText {
		source,
		rest: debug,
		output: String::new(),
	};
	writer.value("");
	writer.output
}

struct FaText<'a> {
	source: &'a str,
	rest: &'a str,
	output: String,
}

impl<'a> FaText<'a> {
	/// The next value, in the field `field` of its object.
	fn value(&mut self, field: &str) {
		if self.rest.starts_with('"') {
			return self.string();
		}
		if self.takes("[") {
			self.output.push('[');
			while !self.takes("]") {
				self.value(field);
				self.separator();
			}
			return self.output.push(']');
		}
		let word = self.word();
		let next = self.rest;
		if word == "Some" {
			self.takes("(");
			self.value(field);
			self.takes(")");
		} else if self.takes(" { ") {
			self.object(next, word);
		} else if self.takes("(") {
			self.output.push_str(union_of(field));
			self.output.push_str(word);
			let start = self.output.len();
			self.value("");
			self.takes(")");
			if self.output[start..].starts_with('{') {
				self.output.insert(start, ' ');
			} else {
				self.output.insert(start, '(');
				self.output.push(')');
			}
		} else if field.is_empty() || word == "Else" {
			self.output.push_str(union_of(field));
			self.output.push_str(word);
		} else {
			self.output.push_str(&enum_member(word));
		}
	}

	fn object(&mut self, text: &str, name: &str) {
		const STRUCTURES: [&str; 5] = [
			"Name",
			"IntegerLiteral",
			"FunctionSignature",
			"PatternField",
			"WhenBranch",
		];
		if !STRUCTURES.contains(&name) {
			self.output.push_str(name);
			self.output.push(' ');
		}
		self.output.push_str("{ ");
		while !self.takes(" }") {
			let field = self.word();
			self.takes(": ");
			self.output.push_str(&field_name(field));
			self.output.push_str(" = ");
			self.value(field);
			self.separator();
		}
		if name == "Name" {
			let mut numbers = text
				.split(|character: char| !character.is_ascii_digit())
				.filter_map(|number| number.parse::<usize>().ok());
			let start = numbers.next().unwrap_or_default();
			let end = numbers.next().unwrap_or_default();
			let text = &self.source[start..end];
			self.output.push_str(&format!(", text = \"{text}\""));
		}
		self.output.push_str(" }");
	}

	/// The comma between two items.
	fn separator(&mut self) {
		if self.takes(", ") {
			self.output.push_str(", ");
		}
	}

	fn string(&mut self) {
		let mut characters = self.rest.char_indices().skip(1);
		self.output.push('"');
		while let Some((index, character)) = characters.next() {
			if character == '"' {
				self.rest = &self.rest[index + 1..];
				break;
			}
			if character != '\\' {
				self.output.push(character);
				continue;
			}
			match characters.next() {
				Some((_, 'u')) => {
					let digits: String = characters
						.by_ref()
						.skip(1)
						.map(|(_, digit)| digit)
						.take_while(|digit| *digit != '}')
						.collect();
					let code = u32::from_str_radix(&digits, 16).ok();
					self.output.extend(code.and_then(char::from_u32));
				}
				Some((_, escaped)) => self.output.extend(['\\', escaped]),
				None => {}
			}
		}
		self.output.push('"');
	}

	fn word(&mut self) -> &'a str {
		let end = self
			.rest
			.find(|character: char| !character.is_alphanumeric() && character != '_')
			.unwrap_or(self.rest.len());
		let (word, rest) = self.rest.split_at(end);
		self.rest = rest;
		word
	}

	fn takes(&mut self, text: &str) -> bool {
		let rest = self.rest.strip_prefix(text);
		self.rest = rest.unwrap_or(self.rest);
		rest.is_some()
	}
}

fn union_of(field: &str) -> &'static str {
	match field {
		"parts" => "StringPart.",
		"pattern" => "WhenBranchPattern.",
		_ => "",
	}
}

fn field_name(name: &str) -> String {
	match name {
		"function" => String::from("callee"),
		"parallel" => String::from("parallelArguments"),
		_ => {
			let mut words = name.split('_');
			let first = words.next().unwrap_or_default().to_string();
			words.fold(first, |name, word| {
				let (initial, rest) = word.split_at(1);
				name + &initial.to_uppercase() + rest
			})
		}
	}
}

fn enum_member(name: &str) -> String {
	match name {
		"Mutates" => String::from("mutation"),
		"Invalidates" => String::from("invalidation"),
		"Where" => String::from("precondition"),
		"Ensures" => String::from("postcondition"),
		"Let" => String::from("constant"),
		"Mutable" => String::from("variable"),
		"Use" => String::from("alias"),
		"MutableUse" => String::from("movableAlias"),
		_ => {
			let (initial, rest) = name.split_at(1);
			initial.to_lowercase() + rest
		}
	}
}

/// A number as Fa writes it, like JavaScript.
fn number(value: f64) -> String {
	let magnitude = value.abs();
	if magnitude == 0.0 {
		return String::from("0");
	}
	if magnitude.is_infinite() {
		return format!("{value}").replace("inf", "Infinity");
	}
	if !(1e-6..1e21).contains(&magnitude) {
		return format!("{value:e}").replace('e', "e+").replace("e+-", "e-");
	}
	value.to_string()
}
