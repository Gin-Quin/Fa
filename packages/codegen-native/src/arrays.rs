//! Arrays and byte sequences: a header, then the items side by side in one block.
//!
//! The runtime moves items as bytes. What depends on their type is written here.

use fa_ir::{Operand, Range, Type};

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

impl Body<'_, '_> {
	/// A proven position in an array.
	pub fn index(&mut self, operand: &Operand) -> Result<Word> {
		self.read(operand, &POSITION)
	}

	/// The header of the items between two positions of an array, which still owns them.
	pub fn view(&mut self, array: &Word, value_type: &Type, bounds: &[Operand; 2]) -> Result<Word> {
		let [start, end] = [self.index(&bounds[0])?, self.index(&bounds[1])?];
		let items = self.writer.item(array, item_type(value_type), &start);
		let length = (self.writer).result(WORD, format_args!("sub {end}, {}", start.name));
		let view = self.writer.temporary(value_type);
		let capacity = Word::new(WORD, 0);
		self.writer.store_header(&view, &items, &length, &capacity);
		Ok(view)
	}

	/// The number of items, as an operation of the IR gives it.
	pub fn length(&mut self, array: &Operand) -> Result<(Word, Type)> {
		let value_type = self.operand_type(array);
		let (Type::Array(_) | Type::Bytes, Some(place)) = (&value_type, array.place()) else {
			return unsupported(format_args!("the length of {value_type}"));
		};
		let (address, _) = self.locate(place)?;
		Ok((self.writer.length(&address), POSITION.clone()))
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
