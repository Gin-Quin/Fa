//! The places and the operands of the IR: finding a value, reading it and giving it to a new
//! owner.

use std::borrow::Cow;

use fa_ir::{Constant, Kind, Operand, PathStep, Place, Type};

use crate::closures::CAPTURED;
use crate::floats::is_float;
use crate::function::Body;
use crate::layout::{Layout, Number, field_offset, integers, payload_offset};
use crate::llvm::{Machine, Word};
use crate::type_functions::{Transfer, moves_whole};
use crate::unsupported::{Result, unsupported};

impl<'a> Body<'_, 'a> {
	/// The address of a value to read and the type of what stands there. An optional reference to
	/// nothing reads as `none`.
	pub fn locate(&mut self, place: &Place) -> Result<(Word, &'a Type)> {
		let (address, stored) = self.source_of(place)?;
		Ok((self.writer.whole(stored, &address)?, stored))
	}

	/// The same, except that the address can be a row, which a move has to empty.
	fn source_of(&mut self, place: &Place) -> Result<(Word, &'a Type)> {
		let (address, stored) = self.designate(place)?;
		let declared = &self.function.local(place.local).value_type;
		if place.path.is_empty() && declared.has_none() && !stored.has_none() {
			return Ok((self.read_optional(&address, stored, declared)?, declared));
		}
		Ok((address, stored))
	}

	/// The address of the storage of a place, which can be a row, and the type of what stands there.
	pub fn designate(&mut self, place: &Place) -> Result<(Word, &'a Type)> {
		// The first step counts the fields of the declared type.
		let mut current = &self.function.local(place.local).value_type;
		let (mut address, mut stored) = self.storage(place.local);
		for step in &place.path {
			let (record, selected) = step.resolve(current).expect("validated place");
			if let PathStep::Shared { tags, name } = step {
				address = self.locate_shared(stored, &address, tags, name)?;
				(current, stored) = (selected, selected);
				continue;
			}
			if step.is_narrowing() {
				address = self.writer.payload(stored, &address);
				(current, stored) = (selected, selected);
				continue;
			}
			address = self.writer.contents(stored, record.kind(), &address);
			if *step == PathStep::Contents {
				let shared = self.writer.load(Machine::Pointer, &address);
				address = self.writer.offset(&shared, CAPTURED);
				(current, stored) = (selected, selected);
				continue;
			}
			address = match (step, record.value_type) {
				(PathStep::Position(position), Type::Record(fields)) => {
					self.writer
						.field(&address, fields, position - record.offset)
				}
				(PathStep::Position(_), _) => address,
				(PathStep::Index(index) | PathStep::Byte(index), collection) => {
					let index = self.index(index)?;
					self.writer.item(collection, &address, &index)
				}
				(PathStep::View(bounds), array @ (Type::Array(..) | Type::Bytes)) => {
					let view = self.view(&address, array, bounds.each_ref())?;
					self.writer.enclose(selected, view)
				}
				(PathStep::View(bounds), Type::String) => {
					self.text_view(&address, selected, bounds.each_ref())?
				}
				_ => return unsupported(format_args!("the step {step:?} in {current}")),
			};
			(current, stored) = (selected, selected);
		}
		Ok((address, stored))
	}

	/// The address of a field that the objects of several members have. The member that the value
	/// holds decides where it stands.
	fn locate_shared(
		&mut self,
		union: &Type,
		address: &Word,
		tags: &[String],
		name: &str,
	) -> Result<Word> {
		let writer = &mut self.writer;
		let found = writer.pointer_temporary();
		for tag in tags {
			let (record, index) = union.tagged_field(tag, name).expect("validated step");
			let data = &union.tagged(tag).expect("validated step").fields[0].value_type;
			let holds = writer.holds(union, address, Kind::Tagged(tag));
			writer.choose(holds, |writer, holds| {
				if holds {
					let member = writer.contents(union, Kind::Tagged(tag), address);
					let (_, object) = writer.open(data, &member);
					let place = writer.offset(&object, field_offset(record.fields, index));
					writer.store(&place, &found);
				}
				Ok(())
			})?;
		}
		Ok(writer.load(Machine::Pointer, &found))
	}

	/// The scalar of type `to` that a place holds. The place still owns it.
	pub fn load(&mut self, address: &Word, from: &Type, to: &Type) -> Result<Word> {
		if from.both_integer_kinds() {
			let slot = self.writer.temporary(to);
			(self.writer).transfer(Transfer::Copy, from, address, to, &slot)?;
			return self.load(&slot, to, to);
		}
		if let Type::Union(_) = from {
			let Some((part, _)) = from.shared(to).next() else {
				return unsupported(format_args!("reading {to} in {from}"));
			};
			let payload = self.writer.offset(address, payload_offset(from));
			return self.load(&payload, part, to);
		}
		let Some(machine) = Layout::of(from).scalar else {
			return unsupported(format_args!("reading {to} in {from}"));
		};
		let value = self.writer.load(machine, address);
		self.writer.convert(value, from, to)
	}

	/// The type of an operand by itself.
	pub fn operand_type(&self, operand: &Operand) -> Type {
		match operand {
			Operand::Constant(constant) => constant.value_type(),
			_ => {
				let place = operand.place().expect("a list is only an argument");
				let found = place.value_type(self.function);
				found.expect("validated place").clone()
			}
		}
	}

	/// The address of an operand that is only read and the type of what stands there. A constant
	/// gets a slot.
	pub fn lend(&mut self, operand: &Operand) -> Result<(Word, Cow<'a, Type>)> {
		if let Operand::Constant(constant) = operand {
			let value_type = constant.value_type();
			let slot = self.writer.temporary(&value_type);
			self.store_constant(constant, &value_type, &slot)?;
			return Ok((slot, Cow::Owned(value_type)));
		}
		let place = operand.place().expect("a list is only an argument");
		let (address, stored) = self.locate(place)?;
		Ok((address, Cow::Borrowed(stored)))
	}

	/// The value of a scalar operand, which its place still owns.
	pub fn read(&mut self, operand: &Operand, to: &Type) -> Result<Word> {
		match operand {
			Operand::Constant(constant) => self.constant(constant, to),
			Operand::Place(place)
			| Operand::Copy(place)
			| Operand::Move(place)
			| Operand::Borrow(place) => {
				let (address, from) = self.locate(place)?;
				let value = self.load(&address, from, to)?;
				if let Operand::Move(place) = operand {
					self.emptied(place)?;
				}
				Ok(value)
			}
			_ => unsupported(format_args!("the operand {operand:?}")),
		}
	}

	/// The value of a scalar operand for a new owner.
	pub fn take(&mut self, operand: &Operand, to: &Type) -> Result<Word> {
		let value = self.read(operand, to)?;
		if let Operand::Constant(_) = operand {
			return Ok(value);
		}
		let Some(place) = operand.place().filter(|_| self.gives(operand)) else {
			return self.writer.copy(value, to);
		};
		if place.path.is_empty() {
			self.clear_local(place.local);
			return Ok(value);
		}
		let (address, from) = self.locate(place)?;
		let layout = Layout::of(from);
		if layout.managed {
			self.writer.clear(&address, layout.size);
		}
		Ok(value)
	}

	/// Writes an operand, for a new owner, in a place that owns nothing yet.
	pub fn store_operand(&mut self, operand: &Operand, to: &Type, target: &Word) -> Result<()> {
		let transfer = match self.gives(operand) {
			true => Transfer::Move,
			false => Transfer::Copy,
		};
		let place = match operand {
			Operand::Constant(constant) => return self.store_constant(constant, to, target),
			Operand::Place(place)
			| Operand::Copy(place)
			| Operand::Borrow(place)
			| Operand::Move(place) => place,
			_ => return unsupported(format_args!("the operand {operand:?}")),
		};
		let (source, from) = self.source_of(place)?;
		if transfer != Transfer::Move {
			return self.writer.transfer(transfer, from, &source, to, target);
		}
		let is_whole = place.path.is_empty();
		let scalar = Layout::of(from).scalar;
		match scalar {
			Some(machine) if is_whole => {
				let value = self.writer.load(machine, &source);
				self.writer.store_as(value, from, to, target)?;
			}
			None if is_whole && from == to => self.writer.move_bytes(from, &source, target)?,
			_ => self.writer.transfer(transfer, from, &source, to, target)?,
		}
		self.emptied(place)?;
		if is_whole && (scalar.is_some() || from == to) {
			self.clear_local(place.local);
		} else if is_whole && moves_whole(from, to) {
			self.vacate(place.local);
		}
		Ok(())
	}

	fn store_constant(&mut self, constant: &Constant, to: &Type, target: &Word) -> Result<()> {
		let part = receiver(constant, to);
		if Layout::of(part).scalar.is_none() {
			return self.writer.store_empty(part, to, target);
		}
		let value = self.constant(constant, part)?;
		self.writer.store_as(value, part, to, target)
	}

	fn constant(&mut self, constant: &Constant, to: &Type) -> Result<Word> {
		Ok(match (constant, to) {
			(Constant::Integer(value), _) if let Some(range) = integers(to) => {
				Word::new(Number::of(range).machine(), value)
			}
			(Constant::Float64(value), _) if is_float(to) => {
				let machine = Layout::of(to).scalar.expect("a float");
				Word::float(machine, value.value())
			}
			(Constant::Boolean(value), Type::Boolean) => Word::boolean(*value),
			(Constant::BigInt(value), Type::BigInt) => self.writer.module.big_integer(value),
			(Constant::String(text), Type::String) => self.writer.module.text(text),
			_ => return unsupported(format_args!("the constant {constant:?} in {to}")),
		})
	}
}

/// The alternative of `to` that a constant enters.
fn receiver<'t>(constant: &Constant, to: &'t Type) -> &'t Type {
	let given = constant.value_type();
	let kind = given.kind().expect("a value");
	let part = to.alternative(kind).or_else(|| to.numeric());
	let part = part.expect("validated constant");
	let holds = |part: &&Type| match (constant, part) {
		(Constant::Integer(value), Type::Integer(range)) => range.contains(*value),
		_ => false,
	};
	// Its value decides between two integer alternatives.
	let other = to.alternatives().iter().find(holds);
	match other {
		Some(other) if to.both_integer_kinds() && !holds(&part) => other,
		_ => part,
	}
}
