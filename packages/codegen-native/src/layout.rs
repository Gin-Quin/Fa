//! How a value of each type is stored: `design/native-code.md`, section 3.

use std::fmt::{self, Display, Formatter};

use fa_ir::{Field, Integer, Range, Type};

use crate::llvm::{BOOLEAN, Machine, list};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
	pub size: u64,
	pub alignment: u64,
	/// What one register holds. An aggregate has none and stays in memory.
	pub scalar: Option<Machine>,
	/// Whether a value can own a block, so that a copy and a release have work to do.
	pub managed: bool,
}

/// Where the place of a selection stands: see `references.rs`.
pub const SELECTED: Machine = Machine::Integer(64);
/// The offset of the view in a selection.
pub const VIEW_OFFSET: u64 = 8;

impl Layout {
	pub fn of(value_type: &Type) -> Self {
		match value_type {
			Type::Integer(_) | Type::Enumeration(_) | Type::Fields(_) => {
				let range = integers(value_type).expect("stored as an integer");
				Self::scalar(Number::of(range).machine())
			}
			Type::Float32 => Self::scalar(Machine::Float),
			Type::Float64 | Type::Percentage => Self::scalar(Machine::Double),
			Type::Boolean => Self::scalar(BOOLEAN),
			Type::Pointer => Self::scalar(Machine::Pointer),
			Type::String | Type::BigInt | Type::Task(_) | Type::Observer | Type::Cell(_) => Self {
				managed: true,
				..Self::scalar(Machine::Pointer)
			},
			// It stays in memory, since most of what happens to it depends on its contents.
			Type::Recursive(_) => Self::header(8),
			// It stays in memory too: who reads it can give it a node, in the place of its owner.
			Type::Source => Self::header(8),
			Type::Array(..) | Type::Bytes => Self::header(24),
			Type::Set(_) | Type::Map(_) => Self::header(32),
			Type::Function(_) => Self::header(16),
			Type::Selection(selection) => Self::selection(&selection.item),
			// A record without data takes a byte, so that two of them never share an address.
			Type::Record(fields) => {
				let layout = Self::structure(fields.iter().map(|field| &field.value_type));
				Self {
					size: layout.size.max(1),
					..layout
				}
			}
			Type::Tagged(member) => Self::structure(member.data()),
			Type::None | Type::Void | Type::Never => Self::structure([]),
			Type::Union(alternatives) => Self::union(alternatives),
		}
	}

	pub fn scalar(machine: Machine) -> Self {
		let size = match machine {
			Machine::Integer(bits) => u64::from(bits.div_ceil(8)),
			Machine::Float => 4,
			Machine::Double | Machine::Pointer | Machine::Row | Machine::Present(_) => 8,
		};
		Self {
			size,
			alignment: size.min(16),
			scalar: Some(machine),
			managed: false,
		}
	}

	fn header(size: u64) -> Self {
		Self {
			size,
			alignment: 8,
			scalar: None,
			managed: true,
		}
	}

	fn structure<'a>(fields: impl IntoIterator<Item = &'a Type>) -> Self {
		let empty = Self {
			size: 0,
			alignment: 1,
			scalar: None,
			managed: false,
		};
		let layout = (fields.into_iter().map(Self::of)).fold(empty, |layout, field| Self {
			size: layout.size.next_multiple_of(field.alignment) + field.size,
			alignment: layout.alignment.max(field.alignment),
			managed: layout.managed || field.managed,
			..layout
		});
		Self {
			size: layout.size.next_multiple_of(layout.alignment),
			..layout
		}
	}

	/// Where the selected place stands, then the value of a view, which has no place.
	fn selection(item: &Type) -> Self {
		if !has_views(item) {
			return Self::scalar(SELECTED);
		}
		let view = Self::of(item.unfold());
		Self {
			size: VIEW_OFFSET + view.size,
			scalar: None,
			// The items of a view belong to their array.
			managed: *item == Type::String,
			..view
		}
	}

	/// The payload has the alignment of the union, and room for each alternative.
	fn union(alternatives: &[Type]) -> Self {
		if let Some(present) = nullable(alternatives) {
			return Self {
				scalar: None,
				..Self::of(present)
			};
		}
		let tag = Self::scalar(tag_type(alternatives));
		let empty = Self {
			size: 0,
			scalar: None,
			..tag
		};
		let largest = (alternatives.iter().map(Self::of)).fold(empty, |largest, part| Self {
			size: largest.size.max(part.size),
			alignment: largest.alignment.max(part.alignment),
			managed: largest.managed || part.managed,
			..largest
		});
		Self {
			size: largest.alignment + largest.size.next_multiple_of(largest.alignment),
			..largest
		}
	}
}

/// The LLVM type of a value in memory.
pub fn stored(value_type: &Type) -> String {
	let layout = Layout::of(value_type);
	match value_type {
		_ if let Some(machine) = layout.scalar => machine.to_string(),
		// The header of a collection: items, length, capacity. A table adds its index.
		Type::Array(..) | Type::Bytes => "{ ptr, i64, i64 }".into(),
		Type::Set(_) | Type::Map(_) => "{ ptr, i64, i64, ptr }".into(),
		// The code of a function and its environment.
		Type::Function(_) => "{ ptr, ptr }".into(),
		Type::Selection(selection) => {
			format!("{{ {SELECTED}, {} }}", stored(selection.item.unfold()))
		}
		Type::Record(fields) => {
			let parts = fields.iter().map(|field| &field.value_type);
			match Layout::structure(parts.clone()).size {
				0 => "{ i8 }".into(),
				_ => structure(parts),
			}
		}
		Type::Tagged(member) => structure(member.data().into_iter()),
		// The payload is an array of integers that have its alignment, so that LLVM leaves the
		// same room before and after it. Each access gives the type of the alternative.
		Type::Union(alternatives) if let Some(present) = nullable(alternatives) => stored(present),
		Type::Union(alternatives) => {
			let (tag, alignment) = (tag_type(alternatives), layout.alignment);
			let count = layout.size / alignment - 1;
			format!("{{ {tag}, [{count} x i{}] }}", alignment * 8)
		}
		Type::None | Type::Void | Type::Never => structure([].into_iter()),
		_ => "ptr".into(),
	}
}

fn structure<'a>(parts: impl Iterator<Item = &'a Type>) -> String {
	let parts: Vec<_> = parts.map(stored).collect();
	format!("{{ {} }}", list(&parts))
}

/// Whether a reference to a value of this type can designate a part of a string or of an array.
pub fn has_views(value_type: &Type) -> bool {
	matches!(
		value_type.unfold(),
		Type::String | Type::Array(..) | Type::Bytes
	)
}

/// The offset of a field from the start of its record.
pub fn field_offset(fields: &[Field], index: usize) -> u64 {
	let layouts = (fields[..=index].iter()).map(|field| Layout::of(&field.value_type));
	let [mut start, mut end] = [0_u64; 2];
	for layout in layouts {
		start = end.next_multiple_of(layout.alignment);
		end = start + layout.size;
	}
	start
}

/// The alternative of an optional type that starts with an address, which is never null: a null one
/// is `none`, and the union has no tag.
pub fn nullable(alternatives: &[Type]) -> Option<&Type> {
	let [present, Type::None] = alternatives else {
		return None;
	};
	let is_address = matches!(
		present,
		Type::String
			| Type::BigInt
			| Type::Pointer
			| Type::Function(_)
			| Type::Recursive(_)
			| Type::Task(_)
			| Type::Observer
			| Type::Cell(_)
	);
	is_address.then_some(present)
}

/// The type of the tag of a union: the position of the alternative that the value holds.
pub fn tag_type(alternatives: &[Type]) -> Machine {
	let last = alternatives.len() - 1;
	Number::of(Range::new(0, last as i64)).machine()
}

/// The offset of the payload of a union. The tag stands before it.
pub fn payload_offset(union: &Type) -> u64 {
	match nullable(union.alternatives()) {
		Some(_) => 0,
		None => Layout::of(union).alignment,
	}
}

/// The integers that a type stores: its values, those of its members or its sets of bits.
pub fn integers(value_type: &Type) -> Option<Range> {
	Some(match value_type {
		Type::Integer(range) => *range,
		Type::Enumeration(members) => {
			let largest = members.iter().map(|member| member.value).max();
			Range::new(0, largest.expect("an enumeration has members"))
		}
		Type::Fields(paths) => Range::new(0, (Integer::ONE << paths.len()) - 1),
		_ => return None,
	})
}

/// The machine integer that holds a range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Number {
	pub bits: u32,
	pub signed: bool,
}

impl Number {
	pub fn of(range: Range) -> Self {
		let signed = range.minimum < 0;
		let magnitude = |value: Integer| {
			let value = if value < 0 { !value } else { value };
			Integer::BITS - value.leading_zeros()
		};
		let bits = magnitude(range.minimum).max(magnitude(range.maximum)) + u32::from(signed);
		Self {
			bits: width(bits),
			signed,
		}
	}

	pub fn machine(self) -> Machine {
		Machine::Integer(self.bits)
	}

	/// The integers of a machine type of up to 128 bits, or of the signed one of 256.
	pub fn range(self) -> Range {
		let unused = Integer::BITS - self.bits;
		if self.signed {
			Range::wide(Integer::MIN >> unused, Integer::MAX >> unused)
		} else {
			Range::wide(Integer::ZERO, Integer::MAX >> (unused - 1))
		}
	}

	/// Whether every value of the machine type is in a range.
	pub fn is_filled_by(self, range: Range) -> bool {
		range.includes(self.range())
	}
}

/// As in the name of a function: `i64`, `u8`.
impl Display for Number {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		let sign = if self.signed { 'i' } else { 'u' };
		write!(output, "{sign}{}", self.bits)
	}
}

/// The machine width with room for `bits`.
fn width(bits: u32) -> u32 {
	bits.max(8).next_power_of_two()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn text(value_type: &Type) -> (String, u64, u64) {
		let layout = Layout::of(value_type);
		(stored(value_type), layout.size, layout.alignment)
	}

	#[test]
	fn an_integer_takes_the_narrowest_width() {
		for (minimum, maximum, bits, signed) in [
			(0, 0, 8, false),
			(0, 255, 8, false),
			(0, 256, 16, false),
			(-1, 127, 8, true),
			(-1, 128, 16, true),
			(-129, 0, 16, true),
			(0, i64::MAX, 64, false),
			(i64::MIN, 0, 64, true),
		] {
			let number = Number::of(Range::new(minimum, maximum));
			assert_eq!(number, Number { bits, signed }, "{minimum}..={maximum}");
			assert!(number.range().includes(Range::new(minimum, maximum)));
		}
		assert_eq!(Number::of(Range::UINT128).range(), Range::UINT128);
		assert_eq!(Number::of(Range::INT128).range(), Range::INT128);
		let hull = Range::wide(Range::INT128.minimum, Range::UINT128.maximum);
		assert_eq!(Number::of(hull).bits, 256);
	}

	#[test]
	fn aggregates_follow_the_alignment_of_their_parts() {
		let field = |name: &str, value_type| Field::new(name, value_type);
		let record = Type::Record(
			vec![
				field("a", Type::Boolean),
				field("b", Type::Integer(Range::INT64)),
				field("c", Type::Boolean),
			]
			.into(),
		);
		assert_eq!(text(&record), ("{ i1, i64, i1 }".into(), 24, 8));
		let optional = Type::union([record, Type::None]);
		assert_eq!(text(&optional), ("{ i8, [3 x i64] }".into(), 32, 8));
		let wide = Type::union([Type::Integer(Range::INT128), Type::None]);
		assert_eq!(text(&wide), ("{ i8, [1 x i128] }".into(), 32, 16));
		let enumeration = Type::union([
			Type::Tagged(fa_ir::Tagged::new("A".into(), None)),
			Type::None,
		]);
		assert_eq!(text(&enumeration), ("{ i8, [0 x i8] }".into(), 1, 1));
	}

	#[test]
	fn only_types_with_blocks_are_managed() {
		let pair = |value_type: Type| Layout::of(&Type::union([value_type, Type::None])).managed;
		assert!(pair(Type::String));
		assert!(pair(Type::dynamic_array(Type::Boolean)));
		assert!(!pair(Type::Float64));
	}
}
