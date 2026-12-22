//! What a name of the text form is, for the parser and the validator alike.

/// The words the text form reserves, which no function and no local is named.
pub(crate) const RESERVED_WORDS: [&str; 15] = [
	"if", "else", "loop", "break", "continue", "return", "function", "or", "true", "false", "none",
	"throw", "throws", "do", "catch",
];

pub(crate) fn is_reserved(text: &str) -> bool {
	RESERVED_WORDS.contains(&text)
}

/// The `name` of the grammar: `identifier [ "." number ] | "%" ( identifier | number )`.
pub(crate) fn is_local_name(text: &str) -> bool {
	if is_reserved(text) {
		return false;
	}
	match text.split_once('.') {
		Some((base, suffix)) => identifier(base) && number(suffix),
		None => is_function_name(text),
	}
}

/// The `function_name` of the grammar: `identifier | "%" ( identifier | number )`.
pub(crate) fn is_function_name(text: &str) -> bool {
	if is_reserved(text) {
		return false;
	}
	match text.strip_prefix('%') {
		Some(generated) => identifier(generated) || number(generated),
		None => identifier(text),
	}
}

pub(crate) fn identifier(text: &str) -> bool {
	text.starts_with(|character: char| character.is_ascii_alphabetic() || character == '_')
		&& text
			.chars()
			.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn number(text: &str) -> bool {
	!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

pub(crate) fn is_tag(text: &str) -> bool {
	if let Some(member) = text.strip_prefix('.') {
		return identifier(member) && !is_reserved(member);
	}
	// A generated declaration number distinguishes repeated source labels.
	let text = match text.strip_prefix('%') {
		Some(label) => match label.split_once('.') {
			Some((owner, label)) if number(owner) => label,
			_ => return false,
		},
		None => text,
	};
	text.contains('.')
		&& text
			.split('.')
			.all(|part| identifier(part) && !is_reserved(part))
}
