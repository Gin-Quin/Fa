//! String operations preserve the original UTF-16 units. Decode only for
//! operations defined on Unicode characters.

use fa_ir::{Operand, StringOperation, Type};
use unicode_segmentation::UnicodeSegmentation;

use crate::{Datum, Frame, text_position};

impl Datum<'_> {
	fn units(&self) -> &[u16] {
		let Datum::Text(text) = self else {
			unreachable!("validated string operand")
		};
		&text.value
	}
}

fn code_points(text: &[u16]) -> impl Iterator<Item = u32> + '_ {
	char::decode_utf16(text.iter().copied())
		.map(|value| value.map_or_else(|error| error.unpaired_surrogate().into(), u32::from))
}

fn utf8_length(text: &[u16]) -> usize {
	char::decode_utf16(text.iter().copied())
		.map(|value| value.unwrap_or(char::REPLACEMENT_CHARACTER).len_utf8())
		.sum()
}

fn space(unit: &u16) -> bool {
	matches!(*unit, 0x9..=0xd | 0x20 | 0xa0 | 0x1680 | 0x2000..=0x200a |
		0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000 | 0xfeff)
}

/// An empty search visits each boundary exactly once, including both ends.
fn matches<'a>(text: &'a [u16], search: &'a [u16]) -> impl Iterator<Item = usize> + Clone + 'a {
	let mut offset = 0;
	std::iter::from_fn(move || {
		let position = offset + text_position(text.get(offset..)?, search, false)?;
		offset = position + search.len().max(1);
		Some(position)
	})
}

impl<'run> Frame<'run, '_, '_> {
	pub(super) fn encode_utf8(&self, units: &[u16]) -> Result<Datum<'run>, i32> {
		let text = self
			.run
			.hold(utf8_length(units), || String::from_utf16_lossy(units))?;
		let (_, byte) = Type::Bytes.bytes().unwrap();
		self.record(
			&Type::Bytes,
			text.value
				.bytes()
				.map(|b| Ok(Datum::Integer(b.into(), Some(byte)))),
		)
	}

	pub(super) fn decode_utf8(
		&self,
		target: &'run Type,
		items: &[Datum],
		lossy: bool,
	) -> Result<Datum<'run>, i32> {
		let bytes = self.run.hold(items.len(), || {
			items
				.iter()
				.map(|byte| byte.integer().as_u8())
				.collect::<Vec<_>>()
		})?;
		if !lossy {
			return match std::str::from_utf8(&bytes.value) {
				Ok(text) => self.text(text.encode_utf16().count(), || {
					text.encode_utf16().collect()
				}),
				Err(error) => self.project(
					Datum::Integer((error.valid_up_to() as i128).into(), None),
					target,
				),
			};
		}
		// Each UTF-8 chunk ends with at most one maximal invalid subpart.
		let units = || {
			bytes.value.utf8_chunks().flat_map(|chunk| {
				chunk
					.valid()
					.encode_utf16()
					.chain((!chunk.invalid().is_empty()).then_some(0xfffd))
			})
		};
		self.text(units().count(), || units().collect())
	}

	pub(super) fn transform(
		&self,
		target: &'run Type,
		operation: StringOperation,
		operands: &[Operand],
	) -> Result<Datum<'run>, i32> {
		use StringOperation::*;
		let args = operands
			.iter()
			.map(|operand| self.read(operand))
			.collect::<Result<Vec<_>, _>>()?;
		if operation == Join {
			let Datum::Record(_, items) = &args[0] else {
				unreachable!("validated string array")
			};
			return self.join(&items.value, args[1].units());
		}
		let text = args[0].units();
		match operation {
			Join => unreachable!(),
			Utf8Length => self.project(
				Datum::Integer((utf8_length(text) as i128).into(), None),
				target,
			),
			WellFormed => Ok(Datum::Boolean(
				char::decode_utf16(text.iter().copied()).all(|value| value.is_ok()),
			)),
			UpperCase | LowerCase => self.case(text, operation == UpperCase),
			Trim | TrimStart | TrimEnd => {
				let mut trimmed = text;
				if operation != TrimEnd {
					while trimmed.first().is_some_and(space) {
						trimmed = &trimmed[1..];
					}
				}
				if operation != TrimStart {
					while trimmed.last().is_some_and(space) {
						trimmed = &trimmed[..trimmed.len() - 1];
					}
				}
				self.text(trimmed.len(), || trimmed.to_vec())
			}
			CodePoints => {
				let (shape, item) = target.array().expect("validated code points");
				let mut points = code_points(text);
				self.record(
					shape.value_type,
					(0..code_points(text).count()).map(|_| {
						self.project(Datum::Integer(points.next().unwrap().into(), None), item)
					}),
				)
			}
			Characters => self.characters(text, target),
			Split => self.split(text, args[1].units(), target),
			Replace | ReplaceAll => self.replace(
				text,
				args[1].units(),
				args[2].units(),
				operation == ReplaceAll,
			),
			Repeat => {
				if text.is_empty() {
					return Ok(args.into_iter().next().unwrap());
				}
				let count = usize::try_from(args[1].integer())
					.map_err(|_| self.run.stop("out of memory"))?;
				self.text(text.len().saturating_mul(count), || text.repeat(count))
			}
			PadStart | PadEnd => {
				let length = args[1].integer();
				let filler = args[2].units();
				if length <= text.len() as i128 || filler.is_empty() {
					return Ok(args.into_iter().next().unwrap());
				}
				let length = usize::try_from(length).map_err(|_| self.run.stop("out of memory"))?;
				self.text(length, || {
					let mut result = Vec::with_capacity(length);
					let padding = filler.iter().cycle().take(length - text.len());
					if operation == PadStart {
						result.extend(padding);
						result.extend_from_slice(text);
					} else {
						result.extend_from_slice(text);
						result.extend(padding);
					}
					result
				})
			}
		}
	}

	/// Apply the full mapping to each well-formed run, preserving the
	/// context of a Greek sigma and retaining every lone surrogate verbatim.
	fn case(&self, text: &[u16], upper: bool) -> Result<Datum<'run>, i32> {
		let decoded = || char::decode_utf16(text.iter().copied());
		let length = decoded()
			.map(|value| match value {
				Ok(c) if upper => c.to_uppercase().map(char::len_utf16).sum(),
				Ok(c) => c.to_lowercase().map(char::len_utf16).sum(),
				Err(_) => 1,
			})
			.sum();
		let _scratch = self.run.hold(utf8_length(text) + 3 * length, || ())?;
		self.text(length, || {
			let mut result = Vec::with_capacity(length);
			let mut run = String::new();
			let flush = |run: &mut String, result: &mut Vec<u16>| {
				let mapped = if upper {
					run.to_uppercase()
				} else {
					run.to_lowercase()
				};
				result.extend(mapped.encode_utf16());
				run.clear();
			};
			for value in decoded() {
				match value {
					Ok(c) => run.push(c),
					Err(error) => {
						flush(&mut run, &mut result);
						result.push(error.unpaired_surrogate());
					}
				}
			}
			flush(&mut run, &mut result);
			result
		})
	}

	/// Replacement characters stand in for lone surrogates while locating
	/// grapheme boundaries. Each stands for one unit of the original text.
	fn characters(&self, text: &[u16], target: &'run Type) -> Result<Datum<'run>, i32> {
		let decoded = self
			.run
			.hold(utf8_length(text), || String::from_utf16_lossy(text))?;
		let mut start = 0;
		let parts = decoded.value.graphemes(true).map(move |part| {
			let end = start + part.encode_utf16().count();
			let chunk = &text[start..end];
			start = end;
			chunk
		});
		self.parts(target, parts)
	}

	fn split(
		&self,
		text: &[u16],
		separator: &[u16],
		target: &'run Type,
	) -> Result<Datum<'run>, i32> {
		if separator.is_empty() {
			return self.parts(target, text.chunks(1));
		}
		let mut start = 0;
		let parts = matches(text, separator)
			.chain([text.len()])
			.map(move |end| {
				let part = &text[start..end];
				start = end + separator.len();
				part
			});
		self.parts(target, parts)
	}

	fn parts<'a>(
		&self,
		target: &'run Type,
		mut parts: impl Iterator<Item = &'a [u16]> + Clone,
	) -> Result<Datum<'run>, i32> {
		let (shape, _) = target.array().expect("validated string array");
		self.record(
			shape.value_type,
			(0..parts.clone().count()).map(|_| {
				let part = parts.next().unwrap();
				self.text(part.len(), || part.to_vec())
			}),
		)
	}

	fn replace(
		&self,
		text: &[u16],
		search: &[u16],
		replacement: &[u16],
		all: bool,
	) -> Result<Datum<'run>, i32> {
		let positions = matches(text, search).take(if all { usize::MAX } else { 1 });
		let count = positions.clone().count();
		let length = (text.len() - search.len() * count)
			.saturating_add(replacement.len().saturating_mul(count));
		self.text(length, || {
			let mut output = Vec::with_capacity(length);
			let mut start = 0;
			for position in positions {
				output.extend_from_slice(&text[start..position]);
				output.extend_from_slice(replacement);
				start = position + search.len();
			}
			output.extend_from_slice(&text[start..]);
			output
		})
	}

	fn join(&self, items: &[Datum], separator: &[u16]) -> Result<Datum<'run>, i32> {
		let gaps = items
			.len()
			.saturating_sub(1)
			.saturating_mul(separator.len());
		let length = items
			.iter()
			.fold(gaps, |size, item| size.saturating_add(item.units().len()));
		self.text(length, || {
			let mut output = Vec::with_capacity(length);
			for (index, item) in items.iter().enumerate() {
				if index != 0 {
					output.extend_from_slice(separator)
				}
				output.extend_from_slice(item.units());
			}
			output
		})
	}
}
