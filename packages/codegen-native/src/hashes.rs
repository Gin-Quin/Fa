//! The hash of a key: equal keys have equal hashes.

use fa_ir::{Range, Type};

use crate::arrays::{POSITION, item_type};
use crate::floats::is_float;
use crate::integers::hull;
use crate::layout::{Layout, Number, field_offset, integers};
use crate::llvm::{Machine, Word};
use crate::module::Writer;
use crate::runtime::{self, WORD};
use crate::type_functions::TypeFunction;
use crate::unsupported::{Result, unsupported};

impl Writer<'_, '_> {
	/// The hash of a key for its table, whose index uses the low bits: every bit of the key counts
	/// there.
	pub fn hash_key(&mut self, key_type: &Type, key: &Word) -> Result<Word> {
		let hash = if Layout::of(key_type).scalar.is_some() {
			self.hash(key_type, key)?
		} else {
			let function = self.type_function(TypeFunction::Hash(key_type.clone()))?;
			self.compute(&runtime::HASH_KEY, &[key.clone(), function])
		};
		Ok(self.join(&hash, &Word::new(WORD, 0)))
	}

	/// The hash of the value at an address.
	pub fn hash(&mut self, value_type: &Type, address: &Word) -> Result<Word> {
		let Some(machine) = Layout::of(value_type).scalar else {
			let function = TypeFunction::Hash(value_type.clone());
			return self.compute_type_function(function, WORD, &[address]);
		};
		if let Some(range) = integers(value_type) {
			return Ok(self.hash_integer(range, address, range));
		}
		let value = self.load(machine, address);
		match value_type {
			Type::Boolean => Ok(self.result(WORD, format_args!("zext {value} to {WORD}"))),
			Type::Pointer => Ok(self.result(WORD, format_args!("ptrtoint {value} to {WORD}"))),
			Type::String => Ok(self.compute(&runtime::HASH_TEXT, &[value])),
			Type::BigInt => Ok(self.compute(&runtime::HASH_BIG, &[value])),
			_ if is_float(value_type) => Ok(self.hash_float(value)),
			_ => unsupported(format_args!("a key of type {value_type}")),
		}
	}

	/// The hash of an integer among those of a larger range. One word is its own hash.
	fn hash_integer(&mut self, range: Range, address: &Word, among: Range) -> Word {
		let number = Number::of(range);
		let mut whole = Number::of(among);
		whole.bits = whole.bits.max(64);
		let value = self.load(number.machine(), address);
		let value = self.resize(&value, number, whole);
		let parts: Vec<_> = (0..whole.bits)
			.step_by(64)
			.map(|start| {
				let part = self.result(value.machine, format_args!("lshr {value}, {start}"));
				self.resize(&part, whole, Number { bits: 64, ..whole })
			})
			.collect();
		let hash = parts
			.into_iter()
			.reduce(|hash, part| self.join(&hash, &part));
		hash.expect("an integer has bits")
	}

	/// The two zeros are the same key, and so are all the bits of NaN.
	fn hash_float(&mut self, value: Word) -> Word {
		let value = self.widen(value);
		// No sum is the negative zero unless both sides are.
		let value = self.combine("fadd", &value, &Word::float(Machine::Double, 0.0));
		let is_nan = self.is_nan(&value);
		let nan = Word::float(Machine::Double, f64::NAN);
		let value = self.result(
			Machine::Double,
			format_args!("select {is_nan}, {nan}, {value}"),
		);
		self.result(WORD, format_args!("bitcast {value} to {WORD}"))
	}

	fn join(&mut self, left: &Word, right: &Word) -> Word {
		self.compute(&runtime::HASH_PAIR, &[left.clone(), right.clone()])
	}

	/// The body of `TypeFunction::Hash`.
	pub fn hash_parts(&mut self, value_type: &Type, address: &Word) -> Result<Word> {
		let total = self.temporary(&POSITION);
		self.store(&Word::new(WORD, 0), &total);
		match value_type {
			Type::Union(alternatives) => {
				let tag = self.load_tag(value_type, address);
				let tag = self.result(WORD, format_args!("zext {tag} to {WORD}"));
				self.each_alternative(value_type, address, |writer, part, payload| {
					// Integers of the two kinds can be equal.
					let hash = if let Type::Integer(range) = part {
						let all = hull(alternatives.iter().filter_map(Type::integer_range));
						writer.hash_integer(*range, payload, all)
					} else {
						let hash = writer.hash(part, payload)?;
						writer.join(&tag, &hash)
					};
					writer.store(&hash, &total);
					Ok(())
				})?;
			}
			Type::Array(..) | Type::Bytes => {
				let length = self.length(address);
				self.store(&length, &total);
				self.each_position(&length, |writer, position| {
					let item = writer.item(value_type, address, position);
					writer.add_hash(&total, item_type(value_type), &item)
				})?;
			}
			Type::Set(_) | Type::Map(_) => self.hash_entries(value_type, address, &total)?,
			Type::Recursive(_) => {
				let hash = self.hash_block(value_type, address)?;
				self.store(&hash, &total);
			}
			_ => {
				let fields = value_type.fields().unwrap_or_default();
				for (index, field) in fields.iter().enumerate() {
					if !field.is_private() {
						let part = self.offset(address, field_offset(fields, index));
						self.add_hash(&total, &field.value_type, &part)?;
					}
				}
			}
		}
		Ok(self.load(WORD, &total))
	}

	fn add_hash(&mut self, total: &Word, value_type: &Type, address: &Word) -> Result<()> {
		let hash = self.hash(value_type, address)?;
		let before = self.load(WORD, total);
		let after = self.join(&before, &hash);
		self.store(&after, total);
		Ok(())
	}

	/// The sum of the hashes does not depend on the order of the entries.
	fn hash_entries(&mut self, table_type: &Type, table: &Word, total: &Word) -> Result<()> {
		let length = self.length(table);
		self.each_position(&length, |writer, position| {
			let entry = writer.item(table_type, table, position);
			let hash = writer.hash_key(item_type(table_type), &entry)?;
			let before = writer.load(WORD, total);
			let after = writer.result(WORD, format_args!("add {before}, {}", hash.name));
			writer.store(&after, total);
			Ok(())
		})
	}
}
