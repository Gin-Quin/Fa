//! Arrays and byte sequences: a header, then the items side by side in one block.
//!
//! The runtime moves items as bytes. What depends on their type is written here.

use std::slice;

use fa_ir::{
	ArrayChange, ArrayStorage, BinaryOperator, Builtin, Kind, LengthUse, Operand, PathStep, Place,
	Range, Type,
};

use crate::comparison::Equality;
use crate::function::Body;
use crate::growing_arrays::is_growing;
use crate::integers::hull;
use crate::layout::{Layout, stored};
use crate::llvm::{BOOLEAN, Machine, Word};
use crate::module::Writer;
use crate::printing::Context;
use crate::runtime::{self, WORD};
use crate::type_functions::{Transfer, TypeFunction};
use crate::unsupported::{Result, unsupported};
use crate::values::moves_last;

/// The parts of a header, which starts with the address of the items.
const LENGTH: u64 = 8;
pub const CAPACITY: u64 = 16;
/// The capacity of a view, more than any array has. A view of a growing array adds it to the
/// position of its first item.
pub const VIEW: u64 = 1 << 62;

/// The least number of items that the new block of a full array can hold.
const LEAST_CAPACITY: u32 = 4;

/// How the generated code holds a position and a length.
pub static POSITION: Type = Type::Integer(Range::NATIVE_INTEGER);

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
		let [items, last_part] = match is_growing(value_type) {
			true => self.writer.segments_from(array, &start),
			false => [
				self.writer.item(value_type, array, &start),
				Word::new(WORD, VIEW),
			],
		};
		let length = (self.writer).result(WORD, format_args!("sub {end}, {}", start.name));
		let view = self.writer.temporary(value_type);
		(self.writer).store_header(&view, &items, &length, &last_part);
		Ok(view)
	}

	/// The header of an operand, which is a collection.
	pub fn sequence(&mut self, operand: &Operand) -> Result<(Word, &'a Type)> {
		if let Some(place) = operand.place() {
			let (address, value_type) = self.locate(place)?;
			let (value_type, address) = self.writer.open(value_type, &address);
			if let Type::Array(..) | Type::Bytes | Type::Set(_) | Type::Map(_) = value_type {
				return Ok((address, value_type));
			}
		}
		let value_type = self.operand_type(operand);
		unsupported(format_args!("an operation on the items of {value_type}"))
	}

	/// Runs `write` with an array whose items stand side by side, as the runtime reads them.
	pub fn with_adjacent_items(
		&mut self,
		operand: &Operand,
		write: impl FnOnce(&mut Self, Word) -> Word,
	) -> Result<Word> {
		let (array, from) = self.sequence(operand)?;
		if !is_growing(from) {
			return Ok(write(self, array));
		}
		let adjacent = Type::dynamic_array(item_type(from).clone());
		let lent = self.writer.temporary(&adjacent);
		(self.writer).transfer(Transfer::Lend, from, &array, &adjacent, &lent)?;
		let result = write(self, lent.clone());
		self.writer.release_lent(from, &adjacent, &lent)?;
		Ok(result)
	}

	/// The number of items, as an operation of the IR gives it.
	pub fn length(&mut self, operand: &Operand, reason: LengthUse) -> Result<(Word, Type)> {
		let (array, value_type) = self.sequence(operand)?;
		let length = match reason {
			LengthUse::Walk => self.writer.length(&array),
			_ => self.writer.count(value_type, &array),
		};
		Ok((length, POSITION.clone()))
	}

	pub fn is_live(&mut self, pool: &Operand, slot: &Operand) -> Result<(Word, Type)> {
		let (pool, _) = self.sequence(pool)?;
		let slot = self.index(slot)?;
		Ok((self.writer.is_live(&pool, &slot), Type::Boolean))
	}

	pub fn departures(&mut self, pool: &Operand, slot: &Operand) -> Result<(Word, Type)> {
		let (pool, _) = self.sequence(pool)?;
		let arguments = [pool, self.index(slot)?];
		let count = self.writer.compute(&runtime::POOL_DEPARTURES, &arguments);
		Ok((count, Type::Integer(Range::new(0, 1_i64 << 48))))
	}

	/// The slot of an item, which the last index gives when the place goes through one.
	pub fn slot_of(&mut self, pool: &Operand, item: &Operand) -> Result<(Word, Type)> {
		let place = item.place().expect("validated item");
		let slot = match place.path.last() {
			Some(PathStep::Index(slot)) => self.index(slot)?,
			_ => {
				let (pool, value_type) = self.sequence(pool)?;
				let (item, _) = self.designate(place)?;
				match self.writer.module.page(value_type) {
					Some(page) if item.is_row() => self.writer.slot_of_row(page, &item),
					// A version of the function that receives a row is called instead of this one.
					Some(_) => {
						self.writer.emit("call void @llvm.trap()");
						Word::new(WORD, 0)
					}
					None => {
						let arguments = [pool, item, size(item_type(value_type))];
						self.writer.compute(&runtime::POOL_SLOT_OF, &arguments)
					}
				}
			}
		};
		Ok((slot, Type::Integer(Range::new(0, 1_i64 << 48))))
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
		self.writer.create_items(&Type::Bytes, &count, &target);
		self.writer.each_position(&count, |writer, position| {
			let place = writer.item(&Type::Bytes, &target, position);
			writer.store(&byte, &place);
			Ok(())
		})
	}

	/// Changes an array, a set or a map in place. The answer, such as an item taken out, goes to
	/// `result`, whose type can be another one.
	pub fn change_array(
		&mut self,
		change: &ArrayChange,
		result: Option<(&Type, &Word)>,
	) -> Result<()> {
		let array_type = change.place.value_type(self.function);
		let (record, item) = array_type
			.and_then(Type::sequence)
			.expect("validated change");
		let collection = record.value_type;
		if let (Builtin::ArrayAppend, Some(source)) = (change.method, change.value) {
			return self.append(change.place, source);
		}
		// The new item can come from the array itself: it is taken before anything moves.
		let new = (change.value)
			.map(|operand| {
				let place = self.writer.temporary(item);
				self.store_operand(operand, item, &place).map(|()| place)
			})
			.transpose()?;
		let indices: Vec<_> = (change.indices.iter())
			.map(|index| self.index(index))
			.collect::<Result<_>>()?;
		let (address, array_type) = self.designate(change.place)?;
		let writer = &mut self.writer;
		let array = writer.contents(array_type, record.kind(), &address);
		match (change.method, indices.as_slice(), new) {
			(Builtin::ArrayPush, [], Some(new)) => {
				let place = writer.push(collection, &array);
				writer.copy_bytes(&new, &place, Layout::of(item).size);
			}
			(Builtin::ArrayInsert, [index], Some(new)) => {
				let place = writer.insert(collection, &array, index);
				writer.copy_bytes(&new, &place, Layout::of(item).size);
			}
			(Builtin::ArrayDelete | Builtin::ArrayTake | Builtin::TableTake, [index], _) => {
				writer.remove(collection, &array, index, result)?;
			}
			(Builtin::PoolAdd, [], Some(new)) => {
				let slot = writer.open_slot(collection, &array);
				let place = writer.item(collection, &array, &slot);
				writer.move_bytes(item, &new, &place)?;
				if let Some((to, target)) = result {
					writer.store_as(slot, &POSITION, to, target)?;
				}
			}
			(Builtin::TablePut, [], Some(new)) => {
				let is_new = writer.put(collection, &array, &new)?;
				if let Some((to, target)) = result {
					writer.store_as(is_new, &Type::Boolean, to, target)?;
				}
			}
			(Builtin::ArrayPop, ..) => {
				let (to, target) = result.expect("a used result");
				writer.pop(collection, &array, to, target)?;
			}
			(Builtin::ArraySwap, [left, right], _) => {
				let arguments = [array, left.clone(), right.clone(), size(item)];
				writer.call(&runtime::ARRAY_SWAP, &arguments);
			}
			(Builtin::ArrayReverse, ..) => {
				writer.call(&runtime::ARRAY_REVERSE, &[array, size(item)]);
			}
			(Builtin::ArraySort, ..) => {
				let order = writer.type_function(TypeFunction::Order(item.clone()))?;
				writer.call(&runtime::ARRAY_SORT, &[array, size(item), order]);
			}
			(Builtin::ArrayReserve, [count], _) => writer.reserve(collection, &array, count),
			_ => unreachable!("validated change"),
		}
		Ok(())
	}

	/// Adds the items of a collection: after the last one, or in the slots of a pool.
	fn append(&mut self, receiver: &Place, source: &Operand) -> Result<()> {
		let place = source.place().expect("validated source");
		let gives = self.gives(source);
		let (given, stored) = match gives {
			// Its items leave with it, and its block goes at the end.
			true => {
				let stored = self.stored_type(place);
				let whole = self.writer.temporary(stored);
				self.store_operand(source, stored, &whole)?;
				(whole, stored)
			}
			false => self.designate(place)?,
		};
		let (from, given_item) = stored.collection().expect("validated source");
		let (address, array_type) = self.designate(receiver)?;
		let (to, item) = array_type.sequence().expect("validated change");
		let writer = &mut self.writer;
		let given = writer.contents(stored, from.kind(), &given);
		let array = writer.contents(array_type, to.kind(), &address);
		let (from, to) = (from.value_type, to.value_type);
		let is_pool = to.is_pool();
		let count = writer.count(from, &given);
		let end = writer.length(&array);
		if !is_pool {
			writer.lengthen(to, &array, &end, &count);
		}
		let is_adjacent = |collection| !is_growing(collection) && collection.key().is_none();
		let keeps_bytes = given_item == item && (gives || !Layout::of(item).managed);
		if keeps_bytes && is_adjacent(from) && is_adjacent(to) {
			let items = writer.load(Machine::Pointer, &given);
			let target = writer.item(to, &array, &end);
			writer.copy_items(&items, &target, &count, item);
		} else {
			// A pool gives its items without the positions of the free slots.
			let counter = (from.is_pool() && !is_pool).then(|| writer.temporary(&POSITION));
			if let Some(counter) = &counter {
				writer.store(&end, counter);
			}
			writer.each_item(from, &given, |writer, position, place| {
				let position = match &counter {
					_ if is_pool => writer.open_slot(to, &array),
					None => writer.result(WORD, format_args!("add {end}, {}", position.name)),
					Some(counter) => {
						let position = writer.load(WORD, counter);
						let next = writer.result(WORD, format_args!("add {position}, 1"));
						writer.store(&next, counter);
						position
					}
				};
				let target = writer.item(to, &array, &position);
				if !gives {
					return writer.transfer(Transfer::Copy, given_item, place, item, &target);
				}
				let place = writer.whole(given_item, place)?;
				writer.hand_over(given_item, &place, item, &target)
			})?;
		}
		if gives {
			writer.release_collection(from, &given);
		}
		Ok(())
	}

	pub fn encode_utf8(&mut self, text: &Operand, to: &Type, target: &Word) -> Result<()> {
		let text = self.read(text, &Type::String)?;
		let target = self.writer.select(to, Kind::Bytes, target);
		self.writer.call(&runtime::ENCODE_UTF8, &[text, target]);
		Ok(())
	}

	/// The names of the flags that are set, bit zero first.
	pub fn flag_names(&mut self, operand: &Operand, to: &Type, target: &Word) -> Result<()> {
		let value_type = self.operand_type(operand);
		let Type::Fields(names) = &value_type else {
			unreachable!("validated flags")
		};
		let flags = self.read(operand, &value_type)?;
		let texts = Type::dynamic_array(Type::String);
		self.store_new(&texts, to, target, |body, array| {
			let writer = &mut body.writer;
			writer.create_items(&texts, &Word::new(WORD, 0), array);
			(names.iter().enumerate()).try_for_each(|(bit, name)| {
				let shifted = writer.result(flags.machine, format_args!("lshr {flags}, {bit}"));
				let is_set = writer.result(BOOLEAN, format_args!("trunc {shifted} to i1"));
				writer.choose(is_set, |writer, is_set| {
					if is_set {
						let text = writer.module.text(name);
						let place = writer.push(&texts, array);
						writer.store(&text, &place);
					}
					Ok(())
				})
			})
		})
	}

	/// Gives the text, or the position of the first byte that is not UTF-8.
	pub fn decode_utf8(&mut self, bytes: &Operand, to: &Type, target: &Word) -> Result<()> {
		let (bytes, _) = self.sequence(bytes)?;
		let writer = &mut self.writer;
		let position = writer.temporary(&POSITION);
		let text = writer.compute(&runtime::DECODE_UTF8, &[bytes, position.clone()]);
		let valid = writer.result(BOOLEAN, format_args!("icmp ne {text}, null"));
		writer.choose(valid, |writer, valid| {
			if valid {
				return writer.store_as(text.clone(), &Type::String, to, target);
			}
			let position = writer.load(WORD, &position);
			writer.store_as(position, &POSITION, to, target)
		})
	}

	pub fn create_array(
		&mut self,
		array: &Type,
		operands: &[Operand],
		target: &Word,
	) -> Result<()> {
		let item = item_type(array);
		let length = Word::new(WORD, operands.len());
		self.writer.create_items(array, &length, target);
		moves_last(operands).try_for_each(|(position, operand)| {
			let place = (self.writer).item(array, target, &Word::new(WORD, position));
			self.store_operand(operand, item, &place)
		})
	}
}

impl Writer<'_, '_> {
	pub fn length(&mut self, array: &Word) -> Word {
		let place = self.offset(array, LENGTH);
		self.load(WORD, &place)
	}

	fn capacity(&mut self, array: &Word) -> Word {
		let place = self.offset(array, CAPACITY);
		self.load(WORD, &place)
	}

	/// The number of items, without the free slots of a pool.
	pub fn count(&mut self, collection: &Type, array: &Word) -> Word {
		match collection.is_pool() {
			true => self.compute(&runtime::POOL_SIZE, std::slice::from_ref(array)),
			false => self.length(array),
		}
	}

	/// The address of an item. A table holds the addresses of its entries.
	pub fn item(&mut self, collection: &Type, address: &Word, position: &Word) -> Word {
		if let Some(page) = self.module.page(collection) {
			return self.row(page, address, position);
		}
		if is_growing(collection) {
			return self.growing_item(collection, address, position);
		}
		let items = self.load(Machine::Pointer, address);
		let is_table = collection.key().is_some();
		let item = match is_table {
			true => Machine::Pointer.to_string(),
			false => stored(item_type(collection)),
		};
		let place = format!("getelementptr inbounds {item}, {items}, {position}");
		let place = self.result(Machine::Pointer, place);
		match is_table {
			true => self.load(Machine::Pointer, &place),
			false => place,
		}
	}

	pub fn store_header(&mut self, target: &Word, items: &Word, length: &Word, capacity: &Word) {
		self.store(items, target);
		for (part, value) in [(LENGTH, length), (CAPACITY, capacity)] {
			let place = self.offset(target, part);
			self.store(value, &place);
		}
	}

	/// Whether a header is that of a view, which stands in a reference or in a statement.
	pub fn is_view(&mut self, header: &Word) -> Word {
		let capacity = self.capacity(header);
		self.result(BOOLEAN, format_args!("icmp uge {capacity}, {VIEW}"))
	}

	/// Writes a new array whose items hold anything.
	pub fn create_items(&mut self, array: &Type, length: &Word, target: &Word) {
		let capacity = match array {
			_ if is_growing(array) => return self.create_segments(array, length, target),
			// An empty array takes its block with its first item.
			Type::Array(_, ArrayStorage::Inline(capacity)) => {
				let is_empty = self.result(BOOLEAN, format_args!("icmp eq {length}, 0"));
				self.result(
					WORD,
					format_args!("select {is_empty}, i64 0, i64 {capacity}"),
				)
			}
			_ => length.clone(),
		};
		let arguments = [capacity.clone(), size(item_type(array))];
		let items = self.compute(&runtime::ALLOCATE_ITEMS, &arguments);
		self.store_header(target, &items, length, &capacity);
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
		if transfer == Transfer::Return {
			return self.return_items(from, source, to, target);
		}
		let (given, item) = (item_type(from), item_type(to));
		let length = self.length(source);
		self.create_items(to, &length, target);
		if from.is_pool() {
			self.call(&runtime::POOL_COPY_HOLES, &[source.clone(), target.clone()]);
		}
		self.each_item(from, source, |writer, position, source| {
			let target = writer.item(to, target, position);
			writer.transfer(transfer, given, source, item, &target)
		})
	}

	/// Gives back to an array the items that were lent in a block of their own.
	fn return_items(&mut self, from: &Type, source: &Word, to: &Type, target: &Word) -> Result<()> {
		let (lent, item) = (item_type(from), item_type(to));
		self.each_item(from, source, |writer, position, source| {
			let target = writer.item(to, target, position);
			writer.transfer(Transfer::Return, lent, source, item, &target)
		})
	}

	/// The place of a new last item, which holds anything.
	fn push(&mut self, array_type: &Type, array: &Word) -> Word {
		let end = self.length(array);
		if is_growing(array_type) {
			self.extend(array_type, array, &Word::new(WORD, 1));
			return self.item(array_type, array, &end);
		}
		// Only a full block needs the runtime.
		let [full, opened] = [(); 2].map(|()| self.label());
		let capacity = self.capacity(array);
		let has_room = self.result(BOOLEAN, format_args!("icmp ne {end}, {}", capacity.name));
		self.go_on_if(&has_room, &full);
		let next = self.result(WORD, format_args!("add {end}, 1"));
		let length = self.offset(array, LENGTH);
		self.store(&next, &length);
		self.jump(&opened);
		self.place(&full);
		self.insert(array_type, array, &end);
		self.place(&opened);
		self.item(array_type, array, &end)
	}

	/// The place of a new item before the one at a position. It holds anything.
	fn insert(&mut self, array_type: &Type, array: &Word, position: &Word) -> Word {
		let arguments = [
			array.clone(),
			position.clone(),
			size(item_type(array_type)),
			least_capacity(array_type),
		];
		self.compute(&runtime::ARRAY_OPEN, &arguments)
	}

	/// Makes sure that the block has room for more items.
	fn reserve(&mut self, array_type: &Type, array: &Word, count: &Word) {
		let arguments = [
			array.clone(),
			count.clone(),
			size(item_type(array_type)),
			least_capacity(array_type),
		];
		self.call(&runtime::ARRAY_RESERVE, &arguments);
	}

	/// Adds items that hold anything after the last one, at `end`.
	fn lengthen(&mut self, array_type: &Type, array: &Word, end: &Word, count: &Word) {
		if is_growing(array_type) {
			return self.extend(array_type, array, count);
		}
		self.reserve(array_type, array, count);
		let next = self.result(WORD, format_args!("add {end}, {}", count.name));
		let length = self.offset(array, LENGTH);
		self.store(&next, &length);
	}

	/// Copies the bytes of items that stand side by side.
	fn copy_items(&mut self, source: &Word, target: &Word, count: &Word, item: &Type) {
		let size = size(item);
		let bytes = self.result(WORD, format_args!("mul {count}, {}", size.name));
		self.emit(format_args!(
			"call void @llvm.memcpy.p0.p0.i64({target}, {source}, {bytes}, i1 false)"
		));
	}

	/// Takes an item out of a collection: for `result`, or to release it.
	fn remove(
		&mut self,
		collection: &Type,
		array: &Word,
		position: &Word,
		result: Option<(&Type, &Word)>,
	) -> Result<()> {
		let item = item_type(collection);
		let place = self.item(collection, array, position);
		let place = self.whole(item, &place)?;
		match result {
			Some((to, target)) => self.hand_over(item, &place, to, target)?,
			None => self.release(item, &place)?,
		}
		let [array, position] = [array, position].map(Word::clone);
		match collection {
			_ if collection.is_pool() => self.call(&runtime::POOL_CLOSE, &[array, position]),
			Type::Array(..) => self.call(&runtime::ARRAY_CLOSE, &[array, position, size(item)]),
			_ => self.call(&runtime::TABLE_REMOVE, &[array, position]),
		}
		Ok(())
	}

	/// Takes the last item out, or gives `none`. A type without `none` proves that there is one.
	fn pop(&mut self, array_type: &Type, array: &Word, to: &Type, target: &Word) -> Result<()> {
		let length = self.length(array);
		let last = self.result(WORD, format_args!("sub {length}, 1"));
		let take = |writer: &mut Self| {
			let place = writer.item(array_type, array, &last);
			writer.hand_over(item_type(array_type), &place, to, target)?;
			let length = writer.offset(array, LENGTH);
			writer.store(&last, &length);
			Ok(())
		};
		if !to.has_none() {
			return take(self);
		}
		let is_empty = self.result(BOOLEAN, format_args!("icmp eq {length}, 0"));
		self.choose(is_empty, |writer, is_empty| match is_empty {
			true => writer.store_empty(&Type::None, to, target),
			false => take(writer),
		})
	}

	/// The order of two items of a sorted array: negative, zero or positive.
	pub fn order(&mut self, item: &Type, left: &Word, right: &Word) -> Result<Word> {
		let order = match item {
			Type::String => Some(&runtime::TEXT_ORDER),
			Type::BigInt => Some(&runtime::BIG_ORDER),
			_ => None,
		};
		if let Some(order) = order {
			let sides = [left, right].map(|side| self.load(Machine::Pointer, side));
			return Ok(self.compute(order, &sides));
		}
		// A union can hold two kinds of integers, which are compared as one.
		let ranges: Vec<_> = (item.alternatives().iter())
			.filter_map(Type::integer_range)
			.collect();
		let number = match item {
			Type::Float32 | Type::Float64 | Type::Percentage => item.clone(),
			_ if !ranges.is_empty() => Type::Integer(hull(ranges)),
			_ => return unsupported(format_args!("sorting items of type {item}")),
		};
		let left = self.load_as(item, left, &number)?;
		let right = self.load_as(item, right, &number)?;
		let [greater, less] = [
			self.is_before(&number, &right, &left)?,
			self.is_before(&number, &left, &right)?,
		]
		.map(|test| self.result(Machine::Integer(32), format_args!("zext {test} to i32")));
		Ok(self.result(
			Machine::Integer(32),
			format_args!("sub {greater}, {}", less.name),
		))
	}

	fn load_as(&mut self, from: &Type, address: &Word, number: &Type) -> Result<Word> {
		let place = self.temporary(number);
		self.transfer(Transfer::Copy, from, address, number, &place)?;
		let machine = Layout::of(number).scalar.expect("a number");
		Ok(self.load(machine, &place))
	}

	/// Whether a number comes before another one. NaN comes after every other float.
	fn is_before(&mut self, number: &Type, left: &Word, right: &Word) -> Result<Word> {
		if let Type::Integer(_) = number {
			let sides = [left.clone(), right.clone()];
			return self.compare(BinaryOperator::Less, [number; 2], sides);
		}
		let is_number = self.result(BOOLEAN, format_args!("fcmp ord {left}, {}", left.name));
		let less = self.result(BOOLEAN, format_args!("fcmp ult {left}, {}", right.name));
		Ok(self.result(BOOLEAN, format_args!("and {is_number}, {}", less.name)))
	}

	/// Returns whether two arrays have the same length and equal items.
	pub fn return_equal_items(
		&mut self,
		equality: Equality,
		(left, first): (&Type, &Word),
		(right, second): (&Type, &Word),
	) -> Result<()> {
		let [length, other_length] = [first, second].map(|array| self.length(array));
		let different = self.label();
		let test = format!("icmp eq {length}, {}", other_length.name);
		let same = self.result(BOOLEAN, test);
		self.go_on_if(&same, &different);
		self.each_position(&length, |writer, position| {
			let one = writer.item(left, first, position);
			let other = writer.item(right, second, position);
			let same = writer.equal(
				equality,
				(item_type(left), &one),
				(item_type(right), &other),
			)?;
			writer.go_on_if(&same, &different);
			Ok(())
		})?;
		self.close("ret i1 true");
		self.place(&different);
		self.close("ret i1 false");
		Ok(())
	}

	pub fn print_items(&mut self, value_type: &Type, array: &Word) -> Result<()> {
		let item = item_type(value_type);
		self.print_literal("[");
		// The first item of a pool can have any slot.
		let count = value_type.is_pool().then(|| self.temporary(&POSITION));
		if let Some(count) = &count {
			self.store(&Word::new(WORD, 0), count);
		}
		self.each_item(value_type, array, |writer, position, place| {
			let printed = match &count {
				None => position.clone(),
				Some(count) => {
					let printed = writer.load(WORD, count);
					let next = writer.result(WORD, format_args!("add {printed}, 1"));
					writer.store(&next, count);
					printed
				}
			};
			let is_first = writer.result(BOOLEAN, format_args!("icmp eq {printed}, 0"));
			writer.choose(is_first, |writer, is_first| {
				if !is_first {
					writer.print_literal(", ");
				}
				Ok(())
			})?;
			writer.print(Context::Inside, item, place)
		})?;
		self.print_literal("]");
		Ok(())
	}

	pub fn release_items(&mut self, value_type: &Type, array: &Word) -> Result<()> {
		let item = item_type(value_type);
		if Layout::of(item).managed {
			self.each_item(value_type, array, |writer, _, place| {
				writer.release(item, place)
			})?;
		}
		self.release_collection(value_type, array);
		Ok(())
	}

	/// Gives back the blocks of a collection, whose items own nothing any more.
	fn release_collection(&mut self, collection: &Type, address: &Word) {
		match collection.key() {
			Some(_) => self.call(&runtime::TABLE_RELEASE, slice::from_ref(address)),
			None => self.release_items_block(collection, address),
		}
	}

	pub fn release_items_block(&mut self, array_type: &Type, array: &Word) {
		if let Some(page) = self.module.page(array_type) {
			return self.release_pages(page, array);
		}
		if is_growing(array_type) {
			let release = match array_type.is_pool() {
				true => &runtime::POOL_RELEASE,
				false => &runtime::GROWING_RELEASE,
			};
			return self.call(release, slice::from_ref(array));
		}
		let items = self.load(Machine::Pointer, array);
		self.call(&runtime::RELEASE, &[items]);
	}

	/// Ends the loan of an array whose items were lent as items of another type.
	pub fn release_lent_items(&mut self, from: &Type, to: &Type, array: &Word) -> Result<()> {
		let (given, item) = (item_type(from), item_type(to));
		self.each_item(to, array, |writer, _, place| {
			writer.release_lent(given, item, place)
		})?;
		self.release_items_block(to, array);
		Ok(())
	}

	/// Repeats what `write` writes for each item, with its position and its place.
	pub fn each_item(
		&mut self,
		collection: &Type,
		array: &Word,
		write: impl FnOnce(&mut Self, &Word, &Word) -> Result<()>,
	) -> Result<()> {
		let length = self.length(array);
		self.each_position(&length, |writer, position| {
			let next = collection.is_pool().then(|| {
				let is_live = writer.is_live(array, position);
				let next = writer.label();
				writer.go_on_if(&is_live, &next);
				next
			});
			let place = writer.item(collection, array, position);
			write(writer, position, &place)?;
			if let Some(next) = next {
				writer.place(&next);
			}
			Ok(())
		})
	}

	/// Repeats what `write` writes for each position from zero up to `length`.
	pub fn each_position(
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

/// The number of items that the first block of an array can hold.
fn least_capacity(array_type: &Type) -> Word {
	let capacity = match array_type {
		Type::Array(_, ArrayStorage::Inline(capacity)) => *capacity,
		_ => LEAST_CAPACITY,
	};
	Word::new(WORD, capacity)
}

/// The size of an item, as an argument of the runtime.
pub fn size(item: &Type) -> Word {
	Word::new(WORD, Layout::of(item).size)
}

/// The type of the items of a collection.
pub fn item_type(value_type: &Type) -> &Type {
	value_type.collection().expect("a collection").1
}
