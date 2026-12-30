//! What a name of the text form is, for the parser and the validator alike.

/// The words the text form reserves, which no function and no local is named.
pub(crate) const RESERVED_WORDS: [&str; 15] = [
	"if", "else", "loop", "break", "continue", "return", "function", "or", "true", "false", "none",
	"throw", "throws", "do", "catch",
];

pub(crate) fn is_reserved(text: &str) -> bool {
	RESERVED_WORDS.contains(&text)
}

/// The `name` of the grammar: `identifier [ "." number ]`, after a `%` when the compiler chose it,
/// or `"%" number`.
pub(crate) fn is_name(text: &str) -> bool {
	if is_reserved(text) {
		return false;
	}
	let (generated, text) = match text.strip_prefix('%') {
		Some(text) => (true, text),
		None => (false, text),
	};
	match text.split_once('.') {
		Some((base, suffix)) => identifier(base) && number(suffix),
		None => identifier(text) || generated && number(text),
	}
}

pub(crate) fn identifier(text: &str) -> bool {
	text.starts_with(|character: char| character.is_ascii_alphabetic() || character == '_')
		&& text
			.chars()
			.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

/// The name of a private field, `#name`. The compiler writes others that no program can declare, with
/// several parts: `#people#friend`.
pub(crate) fn is_private_field(text: &str) -> bool {
	text.starts_with('#') && text.trim_start_matches('#').split('#').all(identifier)
}

fn number(text: &str) -> bool {
	!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

pub(crate) fn is_tag(text: &str) -> bool {
	// The number of a declaration distinguishes repeated source labels.
	let text = match text.split_once('%') {
		Some((label, declaration)) if number(declaration) => label,
		Some(_) => return false,
		None => text,
	};
	if let Some(member) = text.strip_prefix('.') {
		return identifier(member) && !is_reserved(member);
	}
	text.contains('.')
		&& text
			.split('.')
			.all(|part| identifier(part) && !is_reserved(part))
}
