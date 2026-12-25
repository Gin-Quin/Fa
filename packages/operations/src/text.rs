//! Operations on a text, a sequence of UTF-16 code units that can hold a lone surrogate.
//!
//! An engine stores the units as numbers or as bytes. A search works on both: see [`Element`].

use alloc::vec::Vec;

use unicode_segmentation::UnicodeSegmentation;

/// The escape of a character inside the quoted string of a composite value, for the six
/// characters that have one.
pub fn escape(character: char) -> Option<&'static str> {
	Some(match character {
		'\\' => "\\\\",
		'"' => "\\\"",
		'\n' => "\\n",
		'\r' => "\\r",
		'\t' => "\\t",
		'\0' => "\\0",
		_ => return None,
	})
}

/// Whether trimming removes a unit. Every such character is one unit.
pub fn is_space(unit: u16) -> bool {
	matches!(unit, 0x9..=0xd | 0x20 | 0xa0 | 0x1680 | 0x2000..=0x200a |
		0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000 | 0xfeff)
}

/// The code points of a text. A lone surrogate is its own.
pub fn code_points(units: impl Iterator<Item = u16>) -> impl Iterator<Item = u32> {
	char::decode_utf16(units)
		.map(|value| value.map_or_else(|half| half.unpaired_surrogate().into(), u32::from))
}

/// The characters that a reader sees: extended grapheme clusters.
pub fn characters(text: &str) -> impl Iterator<Item = &str> + Clone {
	text.graphemes(true)
}

/// One element of a stored text: a whole code unit, or a byte of a form that gives each unit its
/// own bytes, as UTF-8 gives them to a character.
pub trait Element: Copy + PartialEq {
	/// Whether a code unit starts with this element.
	fn starts_unit(self) -> bool;
}

impl Element for u16 {
	fn starts_unit(self) -> bool {
		true
	}
}

impl Element for u8 {
	fn starts_unit(self) -> bool {
		self & 0xc0 != 0x80
	}
}

/// The code units of a text, each with all of its elements.
pub fn units<T: Element>(text: &[T]) -> impl DoubleEndedIterator<Item = &[T]> + Clone {
	text.chunk_by(|_, next| !next.starts_unit())
}

/// The first or the last position of a text where another one stands. Matches can overlap, and an
/// empty search stands at each unit and at the end.
pub fn position<T: Element>(text: &[T], search: &[T], last: bool) -> Option<usize> {
	let mut positions = 0..=text.len();
	let matches = |&position: &usize| stands(text, search, position);
	if last {
		positions.rfind(matches)
	} else {
		positions.find(matches)
	}
}

fn stands<T: Element>(text: &[T], search: &[T], position: usize) -> bool {
	let end = position + search.len();
	text.get(position).is_none_or(|first| first.starts_unit())
		&& text.get(position..end) == Some(search)
}

/// The positions where a text holds another one, without overlap.
pub fn matches<'a, T: Element>(
	text: &'a [T],
	search: &'a [T],
) -> impl Iterator<Item = usize> + Clone + 'a {
	let mut start = 0;
	core::iter::from_fn(move || {
		let found = (start..=text.len()).find(|&position| stands(text, search, position))?;
		start = found + search.len().max(1);
		Some(found)
	})
}

/// The text with another one in place of the first match, or of all of them.
pub fn replace<T: Element>(text: &[T], search: &[T], replacement: &[T], all: bool) -> Vec<T> {
	let mut result = Vec::new();
	let mut start = 0;
	for position in matches(text, search).take(if all { usize::MAX } else { 1 }) {
		result.extend_from_slice(&text[start..position]);
		result.extend_from_slice(replacement);
		start = position + search.len();
	}
	result.extend_from_slice(&text[start..]);
	result
}

/// The parts of a text between the separators. An empty separator gives each code unit.
pub fn split<'a, T: Element>(
	text: &'a [T],
	separator: &'a [T],
) -> impl Iterator<Item = &'a [T]> + Clone {
	// An empty separator already stands at both ends of the text. The first place ends no part.
	let empty = separator.is_empty();
	let mut start = 0;
	(matches(text, separator).skip(usize::from(empty)))
		.chain((!empty).then_some(text.len()))
		.map(move |end| {
			let part = &text[start..end];
			start = end + separator.len();
			part
		})
}

#[cfg(test)]
mod tests {
	extern crate std;

	use super::*;
	use std::string::String;

	/// Searches the bytes and the code units of the same texts, whose positions must agree.
	fn positions(text: &str, search: &str) -> Vec<usize> {
		let wide = [text, search].map(|text| text.encode_utf16().collect::<Vec<_>>());
		let found: Vec<_> = matches(&wide[0], &wide[1]).collect();
		let [bytes, needle] = [text.as_bytes(), search.as_bytes()];
		let counted = |position: usize| units(&bytes[..position]).count();
		let narrow: Vec<_> = matches(bytes, needle).map(counted).collect();
		assert_eq!(found, narrow, "{text:?} {search:?}");
		for last in [false, true] {
			let expected = position(&wide[0], &wide[1], last);
			assert_eq!(position(bytes, needle, last).map(counted), expected);
		}
		found
	}

	#[test]
	fn a_search_finds_each_place_once() {
		assert_eq!(positions("aaaa", "aa"), [0, 2]);
		assert_eq!(positions("éaé", "é"), [0, 2]);
		assert_eq!(positions("éa", ""), [0, 1, 2]);
		assert_eq!(positions("", ""), [0]);
		assert_eq!(positions("a", "aa"), []);
		assert_eq!(position(b"aaa", b"aa", true), Some(1));
	}

	#[test]
	fn a_replacement_is_literal() {
		let replaced = |text: &str, search: &str, by: &str, all| {
			let result = replace(text.as_bytes(), search.as_bytes(), by.as_bytes(), all);
			String::from_utf8(result).unwrap()
		};
		assert_eq!(replaced("a-b-a", "-", "$&", false), "a$&b-a");
		assert_eq!(replaced("a-b-a", "a", "", true), "-b-");
		assert_eq!(replaced("éa", "", "|", true), "|é|a|");
		assert_eq!(replaced("ab", "x", "y", true), "ab");
	}

	#[test]
	fn a_split_keeps_the_empty_parts() {
		let parts = |text: &'static str, separator: &'static str| {
			let parts = split(text.as_bytes(), separator.as_bytes());
			parts
				.map(|part| str::from_utf8(part).unwrap())
				.collect::<Vec<_>>()
		};
		assert_eq!(parts(",a,,", ","), ["", "a", "", ""]);
		assert_eq!(parts("", ","), [""]);
		assert_eq!(parts("aéb", ""), ["a", "é", "b"]);
		assert!(parts("", "").is_empty());
	}
}
