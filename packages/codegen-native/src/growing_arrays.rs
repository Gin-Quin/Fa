//! Growing arrays: the header of an array over items in segments, which never move.
//!
//! The segments have 8, 8, 16, 32… items. The header starts with the address of the addresses of
//! the segments, and ends with the position of its first item, which only a view changes.

use fa_ir::{ArrayStorage, Type};

use crate::arrays::{CAPACITY, VIEW, item_type, size};
use crate::layout::stored;
use crate::llvm::{Machine, Word};
use crate::module::Writer;
use crate::runtime::{self, WORD};

/// The part of the header that holds the capacity of the other arrays.
const START: u64 = CAPACITY;

pub fn is_growing(value_type: &Type) -> bool {
	matches!(value_type, Type::Array(_, ArrayStorage::Growing))
}

impl Writer<'_, '_> {
	/// The position in the segments of an item of an array or of a view.
	fn segment_position(&mut self, array: &Word, position: &Word) -> Word {
		let start = self.offset(array, START);
		let start = self.load(WORD, &start);
		self.result(WORD, format_args!("add {start}, {}", position.name))
	}

	/// The address of an item. The highest bit of its position is that of the first position of its
	/// segment. The first segment has several, which `or 4` brings to one.
	pub fn growing_item(&mut self, array_type: &Type, array: &Word, position: &Word) -> Word {
		let position = self.segment_position(array, position);
		let position = self.result(WORD, format_args!("and {position}, {}", VIEW - 1));
		let marked = self.result(WORD, format_args!("or {position}, 4"));
		let zeros = format!("call i64 @llvm.ctlz.i64({marked}, i1 true)");
		let zeros = self.result(WORD, zeros);
		let segment = self.result(WORD, format_args!("sub i64 61, {}", zeros.name));
		let bit = self.result(WORD, format_args!("lshr i64 {}, {}", i64::MIN, zeros.name));
		let first = self.result(WORD, format_args!("and {bit}, -8"));
		let inside = self.result(WORD, format_args!("sub {position}, {}", first.name));
		let segments = self.load(Machine::Pointer, array);
		let segment = format!("getelementptr inbounds ptr, {segments}, {segment}");
		let segment = self.result(Machine::Pointer, segment);
		let segment = self.load(Machine::Pointer, &segment);
		let item = stored(item_type(array_type));
		let place = format!("getelementptr inbounds {item}, {segment}, {inside}");
		self.result(Machine::Pointer, place)
	}

	/// The first and the last part of the header of a view that starts at a position.
	pub fn segments_from(&mut self, array: &Word, start: &Word) -> [Word; 2] {
		let start = self.segment_position(array, start);
		[
			self.load(Machine::Pointer, array),
			self.result(WORD, format_args!("or {start}, {VIEW}")),
		]
	}

	/// Writes a new array whose items hold anything.
	pub fn create_segments(&mut self, array_type: &Type, length: &Word, target: &Word) {
		let zero = Word::new(WORD, 0);
		self.store_header(target, &Word::null(), &zero, &zero);
		self.extend(array_type, target, length);
	}

	/// Makes room for more items at the end, which hold anything.
	pub fn extend(&mut self, array_type: &Type, array: &Word, count: &Word) {
		let arguments = [array.clone(), count.clone(), size(item_type(array_type))];
		self.call(&runtime::GROWING_EXTEND, &arguments);
	}
}
