use std::str::Chars;

use super::ParseError;
use crate::Location;

#[derive(Clone, Copy)]
pub(super) struct Token<'text> {
	pub text: &'text str,
	pub position: Location,
}

impl Token<'_> {
	pub fn error(self, message: impl Into<String>) -> ParseError {
		ParseError {
			line: self.position.line,
			column: self.position.column,
			message: message.into(),
		}
	}

	pub fn expected(self, description: &str) -> ParseError {
		let found = if self.text.is_empty() {
			"end of input".into()
		} else {
			format!("{:?}", self.text)
		};
		self.error(format!("expected {description}, found {found}"))
	}

	pub fn is_name(self) -> bool {
		const RESERVED: [&str; 10] = [
			"if", "loop", "else", "or", "return", "break", "continue", "true", "false", "function",
		];
		let name = self.text;
		if RESERVED.contains(&name) {
			return false;
		}
		if let Some(generated) = name.strip_prefix('%') {
			return identifier(generated) || digits(generated);
		}
		if let Some((base, suffix)) = name.split_once('.') {
			return identifier(base) && digits(suffix);
		}
		identifier(name)
	}

	pub fn string(self) -> Result<String, ParseError> {
		let Some(content) = self.text.strip_prefix('"') else {
			return Err(self.expected("a string"));
		};
		let mut characters = content.chars();
		let mut value = String::new();
		let mut column = self.position.column;
		while let Some(character) = characters.next() {
			column = column.saturating_add(1);
			match character {
				'"' => return Ok(value),
				'\\' => {
					let mut escape = self;
					escape.position.column = column;
					let before = characters.as_str().len();
					value.push(escape.escape(&mut characters)?);
					column = column.saturating_add((before - characters.as_str().len()) as u32);
				}
				other => value.push(other),
			}
		}
		Err(self.error("expected a closing quote, found end of line"))
	}

	fn escape(self, characters: &mut Chars<'_>) -> Result<char, ParseError> {
		match characters.next() {
			Some('\\') => Ok('\\'),
			Some('"') => Ok('"'),
			Some('n') => Ok('\n'),
			Some('r') => Ok('\r'),
			Some('t') => Ok('\t'),
			Some('0') => Ok('\0'),
			Some('u') => self.unicode(characters),
			Some(other) => Err(self.error(format!("unknown escape \\{other}"))),
			None => Err(self.error("expected an escape after the backslash")),
		}
	}

	fn unicode(self, characters: &mut Chars<'_>) -> Result<char, ParseError> {
		if characters.next() != Some('{') {
			return Err(self.error("expected \"{\" after \\u"));
		}
		let mut value = 0;
		let mut count = 0;
		for character in characters.by_ref() {
			if let Some(digit) = character.to_digit(16) {
				if count == 6 {
					return Err(self.error(
						"expected one to six hexadecimal digits in a Unicode escape, found more than six",
					));
				}
				value = value * 16 + digit;
				count += 1;
			} else if character != '}' {
				return Err(self.error(format!(
					"expected \"}}\" after Unicode digits, found {character:?}"
				)));
			} else if count == 0 {
				return Err(self.error(
					"expected one to six hexadecimal digits in a Unicode escape, found none",
				));
			} else {
				return char::from_u32(value).ok_or_else(|| {
					self.error(format!(
						"expected a Unicode scalar value, found U+{value:X}"
					))
				});
			}
		}
		Err(self.error("expected \"}\" after Unicode digits, found end of line"))
	}
}

fn identifier(text: &str) -> bool {
	text.starts_with(|character: char| character.is_ascii_alphabetic() || character == '_')
		&& text
			.chars()
			.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn digits(text: &str) -> bool {
	!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

pub(super) fn tokenize(text: &str) -> Vec<Token<'_>> {
	let mut tokens = Vec::new();
	let mut position = Location { line: 1, column: 1 };
	let mut characters = text.chars();
	while !characters.as_str().is_empty() {
		let start = characters.as_str();
		let comment = start.starts_with("--");
		let Some(first) = characters.next() else {
			break;
		};
		if first == '\n' {
			position.line = position.line.saturating_add(1);
			position.column = 1;
			continue;
		}
		if comment {
			while !characters.as_str().is_empty() && !characters.as_str().starts_with('\n') {
				characters.next();
			}
		} else if first == '"' {
			scan_string(&mut characters);
		} else if first.is_ascii_alphanumeric() || matches!(first, '_' | '%' | '-') {
			while characters.as_str().starts_with(|character: char| {
				character.is_ascii_alphanumeric() || matches!(character, '_' | '.')
			}) {
				characters.next();
			}
		}
		let text = &start[..start.len() - characters.as_str().len()];
		if !comment && !first.is_whitespace() {
			tokens.push(Token { text, position });
		}
		position.column = position.column.saturating_add(text.chars().count() as u32);
	}
	tokens.push(Token { text: "", position });
	tokens
}

fn scan_string(characters: &mut Chars<'_>) {
	let mut escaped = false;
	while !characters.as_str().starts_with(['\n', '\r']) {
		let Some(character) = characters.next() else {
			break;
		};
		if character == '"' && !escaped {
			break;
		}
		escaped = character == '\\' && !escaped;
	}
}
