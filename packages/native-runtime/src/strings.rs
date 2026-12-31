//! The string operations of the IR, on the blocks of [`crate::text`]. A position counts UTF-16
//! code units.

use alloc::borrow::Cow;
use alloc::vec::Vec;
use core::mem::MaybeUninit;
use core::ptr::null_mut;
use core::str;

use fa_operations::text::{self, code_points, is_space};

use crate::Global;
use crate::arrays::Array;
use crate::memory::size_with_header;
use crate::output::replace_surrogates;
use crate::text::{
	Text, bytes, code_units, fa_text_copy, is_ascii, join, join_counted, length, units, write,
};
use crate::threads::Fresh;

/// The bytes of code points, some of which can be surrogates.
pub(crate) fn encode(code_points: impl Iterator<Item = u32>) -> Vec<u8> {
	let mut bytes = Vec::new();
	for code in code_points {
		match char::from_u32(code) {
			Some(character) => bytes.extend(character.encode_utf8(&mut [0; 4]).bytes()),
			None => bytes.extend([
				0xed,
				0x80 | (code >> 6 & 0x3f) as u8,
				0x80 | (code & 0x3f) as u8,
			]),
		}
	}
	bytes
}

/// The bytes of a string in which each half of a pair takes its own three bytes. Every code unit
/// then has its own bytes, so a search or a cut never looks inside a character.
fn separate(bytes: &[u8]) -> Cow<'_, [u8]> {
	if bytes.iter().any(|&byte| byte >= 0xf0) {
		encode(code_units(bytes).map(u32::from)).into()
	} else {
		bytes.into()
	}
}

/// The same for a string of the program. An ASCII one says so without a look at its bytes.
///
/// # Safety
/// `text` is the string of a live slot, and it stays live for `'a`.
unsafe fn separate_text<'a>(text: Text) -> Cow<'a, [u8]> {
	// SAFETY: the caller lends the string.
	let (bytes, ascii) = unsafe { (bytes(text), is_ascii(text)) };
	if ascii { bytes.into() } else { separate(bytes) }
}

/// A new string of bytes in which the two halves of a character can stand apart.
fn string(bytes: &[u8]) -> Text {
	if bytes.contains(&0xed) {
		join([&encode(code_points(code_units(bytes))), &[]])
	} else {
		join([bytes, &[]])
	}
}

/// A new array of new strings.
fn strings<'a>(parts: impl Iterator<Item = &'a [u8]>) -> Array {
	Array::of(&parts.map(string).collect::<Vec<_>>())
}

/// A character in a string: its position, and the offset of its first byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cursor {
	text: Text,
	position: usize,
	offset: usize,
}

impl Fresh for Cursor {
	const FRESH: Self = Self::start(null_mut());
}

impl Cursor {
	const fn start(text: Text) -> Self {
		Self {
			text,
			position: 0,
			offset: 0,
		}
	}

	/// The character that holds the code unit at `position`, which is not before this one.
	fn move_to(&mut self, bytes: &[u8], position: usize) {
		while let Some(&byte) = bytes.get(self.offset) {
			let (size, count) = match byte {
				0..0x80 => (1, 1),
				0x80..0xe0 => (2, 1),
				0xe0..0xf0 => (3, 1),
				_ => (4, 2),
			};
			if self.position + count > position {
				return;
			}
			self.position += count;
			self.offset += size;
		}
	}
}

/// The last character found in a string that is not ASCII. A loop over the characters of a string
/// thus never counts them again from its start.
#[cfg(not(test))]
static CURSOR: Global<Cursor> = Global::new();

#[cfg(test)]
extern crate std;

// The tests of the runtime run in several threads.
#[cfg(test)]
std::thread_local! {
	static CURSOR: Global<Cursor> = const { Global::new() };
}

fn with_cursor<R>(change: impl FnOnce(&Global<Cursor>) -> R) -> R {
	#[cfg(not(test))]
	return change(&CURSOR);
	#[cfg(test)]
	return CURSOR.with(change);
}

/// Another string can take the address of one that ends.
///
/// # Safety
/// `text` is the string of a live slot.
pub(crate) unsafe fn forget_cursor(text: Text) {
	/// Stands apart from the releases, since most of them need no more than the question below.
	#[inline(never)]
	fn forget(text: Text) {
		with_cursor(|cursor| {
			cursor.with_known(|cursor| {
				if cursor.text == text {
					cursor.text = null_mut();
				}
			});
		});
	}
	// SAFETY: the caller lends the string.
	if unsafe { !is_ascii(text) } {
		forget(text);
	}
}

/// The other threads can release the block of any string.
pub(crate) fn forget_any_cursor() {
	with_cursor(|cursor| cursor.with_known(|cursor| cursor.text = null_mut()));
}

/// The code units from a position. That of an ASCII string is a byte offset.
///
/// # Safety
/// `text` is the string of a live slot, and it stays live for `'a`.
unsafe fn units_from<'a>(text: Text, position: usize) -> impl Iterator<Item = u16> + 'a {
	// SAFETY: the caller lends the string.
	let (bytes, ascii) = unsafe { (bytes(text), is_ascii(text)) };
	let (skipped, offset) = match ascii {
		true => (position, position),
		false => with_cursor(|cursor| {
			cursor.with(|cursor| {
				if cursor.text != text || cursor.position > position {
					*cursor = Cursor::start(text);
				}
				cursor.move_to(bytes, position);
				(cursor.position, cursor.offset)
			})
		}),
	};
	code_units(&bytes[offset..]).skip(position - skipped)
}

/// The text without the spaces at its start, at its end, or both.
fn trim(bytes: &[u8], start: bool, end: bool) -> &[u8] {
	let spaces = |characters: &mut dyn Iterator<Item = &[u8]>| -> usize {
		characters
			.take_while(|character| code_units(character).all(is_space))
			.map(<[u8]>::len)
			.sum()
	};
	let mut characters = text::units(bytes);
	let before = if start { spaces(&mut characters) } else { 0 };
	let after = if end {
		spaces(&mut characters.rev())
	} else {
		0
	};
	&bytes[before..bytes.len() - after]
}

/// Changes each run between two lone surrogates by itself.
fn change_case(bytes: &[u8], upper: bool) -> Vec<u8> {
	let mut changed = Vec::with_capacity(bytes.len());
	for chunk in bytes.utf8_chunks() {
		let run = chunk.valid();
		let run = if upper {
			run.to_uppercase()
		} else {
			run.to_lowercase()
		};
		changed.extend_from_slice(run.as_bytes());
		changed.extend_from_slice(chunk.invalid());
	}
	changed
}

fn repeat(bytes: &[u8], count: usize) -> Vec<u8> {
	// Stops when no address could reach the end.
	size_with_header(0, bytes.len().saturating_mul(count));
	bytes.repeat(count)
}

/// As many code units as `missing`, from the start of `filler` again and again.
fn padding(filler: &[u8], missing: usize) -> Vec<u8> {
	let filler = separate(filler);
	let length = units(&filler);
	let mut padding = repeat(&filler, missing / length);
	padding.extend(text::units(&filler).take(missing % length).flatten());
	padding
}

/// The characters that a reader sees. U+FFFD stands for a lone surrogate while they are found.
fn characters(bytes: &[u8]) -> Vec<&[u8]> {
	let mut replaced = bytes.to_vec();
	replace_surrogates(&mut replaced);
	let replaced = str::from_utf8(&replaced).expect("no lone surrogate is left");
	let mut rest = bytes;
	text::characters(replaced)
		.map(|character| {
			let (first, others) = rest.split_at(character.len());
			rest = others;
			first
		})
		.collect()
}

/// The position of the first or the last match, or −1.
///
/// # Safety
/// Both are strings of live slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_position(whole: Text, search: Text, last: bool) -> i64 {
	// SAFETY: the caller lends both strings.
	let [whole, search] = [whole, search].map(|text| unsafe { separate_text(text) });
	let position = text::position(&whole, &search, last);
	position.map_or(-1, |position| units(&whole[..position]) as i64)
}

/// # Safety
/// Both are strings of live slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_starts_with(whole: Text, search: Text) -> bool {
	// SAFETY: the caller lends both strings.
	let [whole, search] = [whole, search].map(|text| unsafe { separate_text(text) });
	whole.starts_with(&search)
}

/// # Safety
/// Both are strings of live slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_ends_with(whole: Text, search: Text) -> bool {
	// SAFETY: the caller lends both strings.
	let [whole, search] = [whole, search].map(|text| unsafe { separate_text(text) });
	whole.ends_with(&search)
}

/// The code units from `start` up to but excluding `end`.
///
/// # Safety
/// `text` is the string of a live slot, and `start <= end <= length`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_slice(text: Text, start: usize, end: usize) -> Text {
	// SAFETY: the caller lends the string.
	unsafe {
		if is_ascii(text) {
			return join_counted([&bytes(text)[start..end], &[]], end - start);
		}
		let units = units_from(text, start).take(end - start);
		join([&encode(code_points(units)), &[]])
	}
}

/// The code unit at a position.
///
/// # Safety
/// `text` is the string of a live slot, and `position < length`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_code_unit_at(text: Text, position: usize) -> u32 {
	// SAFETY: the caller lends the string.
	let unit = unsafe { units_from(text, position) }.next();
	unit.expect("a proven position").into()
}

/// The character that starts at a position, or the lone half that stands there.
///
/// # Safety
/// `text` is the string of a live slot, and `position < length`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_code_point_at(text: Text, position: usize) -> Text {
	// SAFETY: the caller lends the string.
	unsafe {
		if is_ascii(text) {
			return fa_text_slice(text, position, position + 1);
		}
		join([
			&encode(code_points(units_from(text, position)).take(1)),
			&[],
		])
	}
}

/// Whether a string holds no lone surrogate.
///
/// # Safety
/// `text` is the string of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_is_well_formed(text: Text) -> bool {
	// SAFETY: the caller lends the string.
	str::from_utf8(unsafe { bytes(text) }).is_ok()
}

/// # Safety
/// `text` is the string of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_change_case(text: Text, upper: bool) -> Text {
	// SAFETY: the caller lends the string.
	join([&change_case(unsafe { bytes(text) }, upper), &[]])
}

/// # Safety
/// `text` is the string of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_trim(text: Text, start: bool, end: bool) -> Text {
	// SAFETY: the caller lends the string.
	join([trim(unsafe { bytes(text) }, start, end), &[]])
}

/// Replaces the first match, or all of them.
///
/// # Safety
/// The three are strings of live slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_replace(
	whole: Text,
	search: Text,
	replacement: Text,
	all: bool,
) -> Text {
	// SAFETY: the caller lends the strings.
	let lend = |text| unsafe { separate_text(text) };
	let [whole, search, replacement] = [whole, search, replacement].map(lend);
	string(&text::replace(&whole, &search, &replacement, all))
}

/// # Safety
/// `text` is the string of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_repeat(text: Text, count: usize) -> Text {
	// SAFETY: the caller lends the string.
	string(&repeat(unsafe { bytes(text) }, count))
}

/// Adds the units of `filler` at the start or at the end, until the string has `target` units.
///
/// # Safety
/// Both are strings of live slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_pad(text: Text, target: usize, filler: Text, start: bool) -> Text {
	// SAFETY: the caller lends both strings.
	let (whole, length, filler) = unsafe { (bytes(text), length(text), bytes(filler)) };
	if target <= length || filler.is_empty() {
		// SAFETY: the string is live.
		return unsafe { fa_text_copy(text) };
	}
	let padding = padding(filler, target - length);
	string(&if start {
		[&padding, whole].concat()
	} else {
		[whole, &padding].concat()
	})
}

/// Writes the code points as an array of `UInt32`.
///
/// # Safety
/// `text` is the string of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_code_points(text: Text, target: &mut MaybeUninit<Array>) {
	// SAFETY: the caller lends the string.
	let points: Vec<u32> = code_points(code_units(unsafe { bytes(text) })).collect();
	target.write(Array::of(&points));
}

/// Writes the characters that a reader sees as an array of strings.
///
/// # Safety
/// `text` is the string of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_characters(text: Text, target: &mut MaybeUninit<Array>) {
	// SAFETY: the caller lends the string.
	let characters = characters(unsafe { bytes(text) });
	target.write(strings(characters.into_iter()));
}

/// Writes the parts between the separators as an array of strings.
///
/// # Safety
/// Both are strings of live slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_split(
	text: Text,
	separator: Text,
	target: &mut MaybeUninit<Array>,
) {
	// SAFETY: the caller lends both strings.
	let [text, separator] = [text, separator].map(|text| unsafe { separate_text(text) });
	target.write(strings(text::split(&text, &separator)));
}

/// # Safety
/// `items` is a live array of strings and `separator` the string of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_text_join(items: &Array, separator: Text) -> Text {
	// SAFETY: the caller lends the strings, and the new one takes the bytes of its parts.
	unsafe {
		let items = items.as_slice::<Text>().iter();
		let texts = items.flat_map(|&item| [separator, item]).skip(1);
		let parts = texts.clone().map(|text| bytes(text));
		let size = (parts.clone()).fold(0, |size, part| size_with_header(size, part.len()));
		if size == texts.map(|text| length(text)).sum() {
			return write(parts, size, size);
		}
		string(&parts.collect::<Vec<_>>().concat())
	}
}

#[cfg(test)]
mod tests {
	extern crate std;

	use super::*;
	use crate::memory::fa_release;
	use crate::text::fa_text_release;

	/// A new string of code units, lent to a function.
	fn with<R>(units: &[u16], read: impl FnOnce(Text) -> R) -> R {
		let text = join([&encode(code_points(units.iter().copied())), &[]]);
		let result = read(text);
		// SAFETY: the string is new, and released once.
		unsafe { fa_text_release(text) };
		result
	}

	/// The code units of a new string, which is released. Its bytes are those of a joined string.
	fn taken(text: Text) -> Vec<u16> {
		// SAFETY: the string is new, and released once.
		unsafe {
			let units: Vec<_> = code_units(bytes(text)).collect();
			assert_eq!(length(text), units.len());
			assert_eq!(bytes(text), encode(code_points(units.iter().copied())));
			fa_text_release(text);
			units
		}
	}

	/// Every text of up to three units among these: the halves of a pair, and characters of one,
	/// two and three bytes, one of which starts with the same byte as a half.
	fn texts() -> Vec<Vec<u16>> {
		const UNITS: [u16; 6] = [0x41, 0xe9, 0xd7ff, 0xd83d, 0xde00, 0x3000];
		let mut texts = std::vec![std::vec![]];
		for size in 0..3 {
			for start in texts.clone() {
				if start.len() == size {
					texts.extend(UNITS.map(|unit| [&start[..], &[unit]].concat()));
				}
			}
		}
		texts
	}

	#[test]
	fn a_position_counts_code_units() {
		for units in texts() {
			with(&units, |text| {
				for start in 0..units.len() {
					// SAFETY: the string is live.
					unsafe {
						assert_eq!(fa_text_code_unit_at(text, start), units[start].into());
						let point = taken(fa_text_code_point_at(text, start));
						let first = code_points(units[start..].iter().copied()).next();
						assert_eq!(
							code_points(point.into_iter()).collect::<Vec<_>>(),
							[first.unwrap()]
						);
						for end in start..=units.len() {
							let slice = taken(fa_text_slice(text, start, end));
							assert_eq!(slice, units[start..end]);
						}
					}
				}
			});
		}
	}

	/// The same search on the bytes of the strings and on their code units.
	#[test]
	fn a_search_finds_code_units() {
		let texts = texts();
		let replacement = [0xde00, 0x41, 0xd83d];
		for units in &texts {
			with(units, |text| {
				for search in texts.iter().filter(|search| search.len() < 3) {
					with(search, |needle| {
						// SAFETY: the strings are live.
						unsafe {
							for last in [false, true] {
								let expected = text::position(units, search, last);
								let expected = expected.map_or(-1, |position| position as i64);
								assert_eq!(fa_text_position(text, needle, last), expected);
							}
							let ends = units.ends_with(search);
							assert_eq!(fa_text_ends_with(text, needle), ends);
							let starts = units.starts_with(search);
							assert_eq!(fa_text_starts_with(text, needle), starts);
							for all in [false, true] {
								let replaced = with(&replacement, |replacement| {
									fa_text_replace(text, needle, replacement, all)
								});
								let expected = text::replace(units, search, &replacement, all);
								assert_eq!(taken(replaced), expected);
							}
						}
					});
				}
			});
		}
	}

	#[test]
	fn padding_and_repetition_join_the_halves() {
		let texts = texts();
		for units in &texts {
			with(units, |text| {
				for count in 0..4 {
					// SAFETY: the string is live.
					let repeated = taken(unsafe { fa_text_repeat(text, count) });
					assert_eq!(repeated, units.repeat(count));
				}
				for filler in texts.iter().filter(|filler| !filler.is_empty()) {
					let missing: Vec<_> = filler.iter().copied().cycle().take(4).collect();
					let target = units.len() + 4;
					with(filler, |filler| {
						// SAFETY: the strings are live.
						unsafe {
							let before = taken(fa_text_pad(text, target, filler, true));
							assert_eq!(before, [&missing[..], units].concat());
							let after = taken(fa_text_pad(text, target, filler, false));
							assert_eq!(after, [&units[..], &missing].concat());
							let same = taken(fa_text_pad(text, units.len(), filler, false));
							assert_eq!(same, *units);
						}
					});
				}
			});
		}
	}

	/// The code units of new strings, whose array ends here.
	fn parts(write: impl FnOnce(&mut MaybeUninit<Array>)) -> (Vec<Vec<u16>>, Array) {
		let mut target = MaybeUninit::uninit();
		write(&mut target);
		// SAFETY: the array was written, and its strings are live.
		unsafe {
			let array = target.assume_init();
			let texts = array.as_slice::<Text>().iter();
			let parts = texts.map(|&text| code_units(bytes(text)).collect());
			(parts.collect(), array)
		}
	}

	/// Joins the strings of an array, which ends here.
	fn joined(array: Array, separator: Text) -> Vec<u16> {
		// SAFETY: the array and its strings are live, and released once.
		unsafe {
			let whole = taken(fa_text_join(&array, separator));
			for &text in array.as_slice::<Text>() {
				fa_text_release(text);
			}
			fa_release(array.block());
			whole
		}
	}

	#[test]
	fn a_join_undoes_a_split() {
		let texts = texts();
		for units in &texts {
			with(units, |text| {
				for separator in texts.iter().filter(|separator| separator.len() < 3) {
					with(separator, |needle| {
						// SAFETY: the strings are live.
						let (parts, array) =
							parts(|target| unsafe { fa_text_split(text, needle, target) });
						let expected: Vec<_> = text::split(units, separator).collect();
						assert_eq!(parts, expected);
						assert_eq!(joined(array, needle), *units);
					});
				}
			});
		}
	}

	#[test]
	fn a_lone_half_is_a_character() {
		let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
		let lone = std::vec![0xd83d];
		let text = [&units("e\u{301}🇫🇷")[..], &lone, &units("\r\n")].concat();
		with(&text, |text| {
			// SAFETY: the string is live.
			let (parts, array) = parts(|target| unsafe { fa_text_characters(text, target) });
			assert_eq!(parts, [units("e\u{301}"), units("🇫🇷"), lone, units("\r\n")]);
			with(&[], |empty| {
				joined(array, empty);
			});
			let mut target = MaybeUninit::uninit();
			// SAFETY: the string is live, and the array released once.
			unsafe {
				fa_text_code_points(text, &mut target);
				let array = target.assume_init();
				let points = array.as_slice::<u32>();
				assert_eq!(points, [0x65, 0x301, 0x1f1eb, 0x1f1f7, 0xd83d, 0x0d, 0x0a]);
				fa_release(array.block());
			}
		});
	}

	#[test]
	fn case_and_spaces_leave_the_lone_halves() {
		let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
		// A final sigma ends the run before a lone half.
		let text = [&units("Straße ΟΣ")[..], &[0xd83d], &units("ΟΣa")].concat();
		with(&text, |text| {
			// SAFETY: the string is live.
			unsafe {
				let upper = [&units("STRASSE ΟΣ")[..], &[0xd83d], &units("ΟΣA")].concat();
				assert_eq!(taken(fa_text_change_case(text, true)), upper);
				let lower = [&units("straße ος")[..], &[0xd83d], &units("οσa")].concat();
				assert_eq!(taken(fa_text_change_case(text, false)), lower);
				assert!(!fa_text_is_well_formed(text));
			}
		});
		with(&units("\u{feff}\t é😀\u{3000}\n"), |text| {
			// SAFETY: the string is live.
			unsafe {
				assert_eq!(taken(fa_text_trim(text, true, true)), units("é😀"));
				assert_eq!(
					taken(fa_text_trim(text, true, false)),
					units("é😀\u{3000}\n")
				);
				assert_eq!(
					taken(fa_text_trim(text, false, true)),
					units("\u{feff}\t é😀")
				);
				assert!(fa_text_is_well_formed(text));
			}
		});
		with(&units(" \n "), |text| {
			// SAFETY: the string is live.
			unsafe {
				assert_eq!(taken(fa_text_trim(text, true, true)), []);
				assert_eq!(taken(fa_text_trim(text, false, true)), []);
			}
		});
	}
}
