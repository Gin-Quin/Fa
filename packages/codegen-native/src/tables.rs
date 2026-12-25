//! Sets and maps: arrays whose entries have a block each, with an index of the hashes of the keys.
//!
//! The runtime finds a position from a hash. What depends on the type of the keys is written here.

use fa_ir::{Operand, Type};

use crate::arrays::{POSITION, item_type, size};
use crate::comparison::Equality;
use crate::function::Body;
use crate::layout::{Layout, field_offset};
use crate::llvm::{BOOLEAN, Machine, Word};
use crate::module::Writer;
use crate::runtime::{self, WORD};
use crate::type_functions::{Transfer, TypeFunction};
use crate::unsupported::Result;

impl Body<'_, '_> {
	/// Puts the entries one after the other in a new table. An array holds them before, since the
	/// moves wait for the other operands.
	pub fn create_table(
		&mut self,
		table: &Type,
		operands: &[Operand],
		target: &Word,
	) -> Result<()> {
		let entries = Type::Array(Box::new(item_type(table).clone()));
		let array = self.writer.temporary(&entries);
		self.create_array(&entries, operands, &array)?;
		let writer = &mut self.writer;
		writer.clear(target, Layout::of(table).size);
		let count = Word::new(WORD, operands.len());
		writer.each_position(&count, |writer, position| {
			let entry = writer.item(&entries, &array, position);
			writer.put(table, target, &entry).map(|_| ())
		})?;
		let items = writer.load(Machine::Pointer, &array);
		writer.call(&runtime::RELEASE, &[items]);
		Ok(())
	}

	/// The position of a key, or -1.
	pub fn key_index(&mut self, table: &Operand, key: &Operand) -> Result<(Word, Type)> {
		let (address, table) = self.sequence(table)?;
		let key_type = table.key().expect("validated table");
		let own_key = self.writer.temporary(key_type);
		self.store_operand(key, key_type, &own_key)?;
		let (_, position) = self.writer.find(table, &address, &own_key)?;
		self.writer.release(key_type, &own_key)?;
		Ok((position, POSITION.clone()))
	}
}

impl Writer<'_, '_> {
	/// The hash of a key and its position in a table, or -1. An entry starts with its key, so its
	/// address is also that of its key.
	fn find(&mut self, table_type: &Type, table: &Word, key: &Word) -> Result<(Word, Word)> {
		let key_type = table_type.key().expect("a table");
		// The index uses the low bits, where every bit of the key has to count.
		let hash = self.hash(key_type, key)?;
		let hash = self.compute(&runtime::HASH_PAIR, &[hash, Word::new(WORD, 0)]);
		let equal = TypeFunction::Equal(Equality::Keys, key_type.clone(), key_type.clone());
		let equal = self.type_function(equal)?;
		let arguments = [table.clone(), key.clone(), hash.clone(), equal];
		let position = self.compute(&runtime::TABLE_FIND, &arguments);
		Ok((hash, position))
	}

	/// Gives an entry to a table and tells whether its key is new.
	pub fn put(&mut self, table_type: &Type, table: &Word, entry: &Word) -> Result<Word> {
		let function = TypeFunction::Put(table_type.clone());
		self.compute_type_function(function, BOOLEAN, &[table, entry])
	}

	/// A key that the table has already keeps its position. A map takes the new entry there.
	pub fn put_entry(&mut self, table_type: &Type, table: &Word, entry: &Word) -> Result<Word> {
		let item = item_type(table_type);
		let bytes = Layout::of(item).size;
		let (hash, position) = self.find(table_type, table, entry)?;
		let is_new = self.result(BOOLEAN, format_args!("icmp slt {position}, 0"));
		self.choose(is_new.clone(), |writer, is_new| {
			if is_new {
				let arguments = [table.clone(), hash.clone(), size(item)];
				let place = writer.compute(&runtime::TABLE_PUSH, &arguments);
				writer.copy_bytes(entry, &place, bytes);
			} else if let Type::Map(_) = table_type {
				let place = writer.item(table_type, table, &position);
				writer.release(item, &place)?;
				writer.copy_bytes(entry, &place, bytes);
			} else {
				writer.release(item, entry)?;
			}
			Ok(())
		})?;
		Ok(is_new)
	}

	pub fn copy_table(&mut self, table_type: &Type, source: &Word, target: &Word) -> Result<()> {
		let item = item_type(table_type);
		let arguments = [source.clone(), target.clone(), size(item)];
		self.call(&runtime::TABLE_COPY, &arguments);
		let length = self.length(source);
		self.each_position(&length, |writer, position| {
			let source = writer.item(table_type, source, position);
			let target = writer.item(table_type, target, position);
			writer.transfer(Transfer::Copy, item, &source, item, &target)
		})
	}

	/// Returns whether two tables have the same keys, in any order, and equal values.
	pub fn return_equal_entries(
		&mut self,
		equality: Equality,
		table_type: &Type,
		first: &Word,
		second: &Word,
	) -> Result<()> {
		let [length, other_length] = [first, second].map(|table| self.length(table));
		let different = self.label();
		let same_length = format!("icmp eq {length}, {}", other_length.name);
		let same_length = self.result(BOOLEAN, same_length);
		self.go_on_if(&same_length, &different);
		self.each_position(&length, |writer, position| {
			let one = writer.item(table_type, first, position);
			let (_, position) = writer.find(table_type, second, &one)?;
			let found = writer.result(BOOLEAN, format_args!("icmp sge {position}, 0"));
			writer.go_on_if(&found, &different);
			if let Type::Map(item) = table_type {
				let other = writer.item(table_type, second, &position);
				let fields = item.fields().expect("a pair");
				let offset = field_offset(fields, 1);
				let [one, other] = [one, other].map(|entry| writer.offset(&entry, offset));
				let value = &fields[1].value_type;
				let same = writer.equal(equality, (value, &one), (value, &other))?;
				writer.go_on_if(&same, &different);
			}
			Ok(())
		})?;
		self.close("ret i1 true");
		self.place(&different);
		self.close("ret i1 false");
		Ok(())
	}
}
