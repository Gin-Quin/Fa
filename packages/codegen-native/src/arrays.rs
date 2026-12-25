//! Arrays and byte sequences: a header, then the items side by side in one block.
//!
//! The runtime moves items as bytes. What depends on their type is written here.

use fa_ir::{Kind, Operand, Range, Type};

use crate::function::Body;
use crate::layout::Layout;
use crate::llvm::{BOOLEAN, Machine, Word};
use crate::module::Writer;
use crate::runtime::{self, WORD};
use crate::type_functions::Transfer;
use crate::unsupported::{Result, unsupported};
use crate::values::moves_last;

/// The parts of a header, which starts with the address of the items.
const LENGTH: u64 = 8;
const CAPACITY: u64 = 16;

/// How the generated code holds a position and a length.
static POSITION: Type = Type::Integer(Range::NATIVE_INTEGER);

impl<'a> Body<'_, 'a> {
	/// A proven position in an array.
	pub fn index(&mut self, operand: &Operand) -> Result<Word> {
		self.read(operand, &POSITION)
	}

	/// The header of the items between two positions of an array, which still owns them.
	pub fn view(
		&mut self,
		array: &Word,
		value_type: &Type,
		[start, end]: [&Operand; 2],
	) -> Result<Word> {
		let [start, end] = [self.index(start)?, self.index(end)?];
		let items = self.writer.item(array, item_type(value_type), &start);
		let length = (self.writer).result(WORD, format_args!("sub {end}, {}", start.name));
		let view = self.writer.temporary(value_type);
		let capacity = Word::new(WORD, 0);
		self.writer.store_header(&view, &items, &length, &capacity);
		Ok(view)
	}

	/// The header of an operand, which is an array or bytes.
	pub fn sequence(&mut self, operand: &Operand) -> Result<(Word, &'a Type)> {
		if let Some(place) = operand.place() {
			let (address, value_type) = self.locate(place)?;
			if let Type::Array(_) | Type::Bytes = value_type {
				return Ok((address, value_type));
			}
		}
		let value_type = self.operand_type(operand);
		unsupported(format_args!("an operation on the items of {value_type}"))
	}

	/// The number of items, as an operation of the IR gives it.
	pub fn length(&mut self, operand: &Operand) -> Result<(Word, Type)> {
		let (array, _) = self.sequence(operand)?;
		Ok((self.writer.length(&array), POSITION.clone()))
	}

	pub fn slice(
		&mut self,
		[sequence, start, end]: &[Operand; 3],
		to: &Type,
		target: &Word,
	) -> Result<()> {
		let (array, from) = self.sequence(sequence)?;
		let view = self.view(&array, from, [start, end])?;
		(self.writer).transfer(Transfer::Copy, from, &view, to, target)
	}

	/// Copies an array as bytes, or bytes as an array: both have the same layout.
	pub fn copy_as_other_kind(
		&mut self,
		operand: &Operand,
		to: &Type,
		target: &Word,
	) -> Result<()> {
		let (source, from) = self.sequence(operand)?;
		let other = match from {
			Type::Bytes => to.array(),
			_ => to.bytes(),
		};
		let (other, _) = other.expect("validated conversion");
		let target = self.writer.select(to, other.kind(), target);
		(self.writer).transfer(Transfer::Copy, from, &source, other.value_type, &target)
	}

	pub fn fill_bytes(
		&mut self,
		count: &Operand,
		byte: &Operand,
		to: &Type,
		target: &Word,
	) -> Result<()> {
		let item = item_type(&Type::Bytes);
		let count = self.index(count)?;
		let byte = self.read(byte, item)?;
		let target = self.writer.select(to, Kind::Bytes, target);
		self.writer.create_items(item, &count, &target);
		self.writer.each_position(&count, |writer, position| {
			let place = writer.item(&target, item, position);
			writer.store(&byte, &place);
			Ok(())
		})
	}

	pub fn encode_utf8(&mut self, text: &Operand, to: &Type, target: &Word) -> Result<()> {
		let text = self.read(text, &Type::String)?;
		let target = self.writer.select(to, Kind::Bytes, target);
		self.writer.call(&runtime::ENCODE_UTF8, &[text, target]);
		Ok(())
	}

	/// Gives the text, or the position of the first byte that is not UTF-8.
	pub fn decode_utf8(&mut self, bytes: &Operand, to: &Type, target: &Word) -> Result<()> {
		let (bytes, _) = self.sequence(bytes)?;
		let writer = &mut self.writer;
		let position = writer.temporary(&POSITION);
		let text = writer.compute(&runtime::DECODE_UTF8, &[bytes, position.clone()]);
		let valid = writer.result(BOOLEAN, format_args!("icmp ne {text}, null"));
		let [success, failure, end] = [(); 3].map(|()| writer.label());
		writer.branch(&valid, &success, &failure);
		writer.place(&success);
		writer.store_as(text, &Type::String, to, target)?;
		writer.jump(&end);
		writer.place(&failure);
		let position = writer.load(WORD, &position);
		writer.store_as(position, &POSITION, to, target)?;
		writer.place(&end);
		Ok(())
	}

	pub fn create_array(&mut self, item: &Type, operands: &[Operand], target: &Word) -> Result<()> {
		let length = Word::new(WORD, operands.len());
		self.writer.create_items(item, &length, target);
		moves_last(operands).try_for_each(|(position, operand)| {
			let place = (self.writer).item(target, item, &Word::new(WORD, position));
			self.store_operand(operand, item, &place)
		})
	}
}

impl Writer<'_, '_> {
	pub fn length(&mut self, array: &Word) -> Word {
		let place = self.offset(array, LENGTH);
		self.load(WORD, &place)
	}

	/// The address of an item.
	pub fn item(&mut self, array: &Word, item: &Type, position: &Word) -> Word {
		let items = self.load(Machine::Pointer, array);
		let item = Layout::of(item).text;
		let place = format!("getelementptr inbounds {item}, {items}, {position}");
		self.result(Machine::Pointer, place)
	}

	fn store_header(&mut self, target: &Word, items: &Word, length: &Word, capacity: &Word) {
		self.store(items, target);
		for (part, value) in [(LENGTH, length), (CAPACITY, capacity)] {
			let place = self.offset(target, part);
			self.store(value, &place);
		}
	}

	/// Writes a new array whose items hold anything.
	pub fn create_items(&mut self, item: &Type, length: &Word, target: &Word) {
		let size = Word::new(WORD, Layout::of(item).size);
		let items = self.compute(&runtime::ALLOCATE_ITEMS, &[length.clone(), size]);
		self.store_header(target, &items, length, length);
	}

	/// Gives the items to a new array. After a move, the source still owns its block and what the
	/// items kept.
	pub fn transfer_items(
		&mut self,
		transfer: Transfer,
		from: &Type,
		source: &Word,
		to: &Type,
		target: &Word,
	) -> Result<()> {
		let (given, item) = (item_type(from), item_type(to));
		let length = self.length(source);
		self.create_items(item, &length, target);
		self.each_position(&length, |writer, position| {
			let source = writer.item(source, given, position);
			let target = writer.item(target, item, position);
			writer.transfer(transfer, given, &source, item, &target)
		})
	}

	pub fn release_items(&mut self, value_type: &Type, array: &Word) -> Result<()> {
		let item = item_type(value_type);
		if Layout::of(item).managed {
			let length = self.length(array);
			self.each_position(&length, |writer, position| {
				let place = writer.item(array, item, position);
				writer.release(item, &place)
			})?;
		}
		let items = self.load(Machine::Pointer, array);
		self.call(&runtime::RELEASE, &[items]);
		Ok(())
	}

	/// Repeats what `write` writes for each position from zero up to `length`.
	fn each_position(
		&mut self,
		length: &Word,
		write: impl FnOnce(&mut Self, &Word) -> Result<()>,
	) -> Result<()> {
		let counter = self.temporary(&POSITION);
		self.store(&Word::new(WORD, 0), &counter);
		let [next_round, body, end] = [(); 3].map(|()| self.label());
		self.place(&next_round);
		let position = self.load(WORD, &counter);
		let inside = self.result(
			BOOLEAN,
			format_args!("icmp ult {position}, {}", length.name),
		);
		self.branch(&inside, &body, &end);
		self.place(&body);
		write(self, &position)?;
		let next = self.result(WORD, format_args!("add {position}, 1"));
		self.store(&next, &counter);
		self.jump(&next_round);
		self.place(&end);
		Ok(())
	}
}

/// The type of the items of an array or of a byte sequence.
fn item_type(value_type: &Type) -> &Type {
	let sequence = value_type.array().or_else(|| value_type.bytes());
	sequence.expect("an array or bytes").1
}
