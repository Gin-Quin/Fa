//! The destructors of the program: `design/native-code.md`, section 5.
//!
//! The ownership pass says where a destructor runs. What only the running program knows is
//! whether a local still owns its value, and what was moved out of it.

use std::collections::HashMap;

use fa_ir::{
	Block, Function, FunctionId, Kind, LocalId, Operand, Ownership, Place, Statement, Type,
};

use crate::calls::Ending;
use crate::convention::Slots;
use crate::function::Body;
use crate::held::Held;
use crate::layout::Layout;
use crate::llvm::{BOOLEAN, Machine, Word};
use crate::module::Writer;
use crate::runtime::{self, WORD};
use crate::type_functions::TypeFunction;
use crate::unsupported::{Result, unsupported};

/// What a function remembers about the locals that a destructor can end.
#[derive(Default)]
pub struct Lives {
	/// Whether each of these locals owns a value.
	live: HashMap<LocalId, Word>,
	/// Each place below them that a move can empty, and the slot of its address, which is null
	/// while the place keeps its value.
	holes: Vec<(Place, Word)>,
}

impl<'a> Body<'_, 'a> {
	/// Reserves what the destructors of the function need.
	pub fn prepare_destructors(&mut self, id: FunctionId) -> Result<()> {
		let body = &self.function.body;
		self.prepare_lives(body);
		let defers = |statement| matches!(statement, &Statement::DeferChild { .. });
		if body.all_statements().any(defers) {
			let machine = match self.convention.receives_row(0) {
				true => Machine::Row,
				false => Machine::Pointer,
			};
			let destructor = (self.writer).type_function(TypeFunction::Destroy(id, machine))?;
			let waiting = (self.writer).compute(&runtime::OPEN_DESTRUCTOR, &[destructor]);
			self.at_exit(Ending::DestroyChildren(waiting));
		}
		Ok(())
	}

	/// Reserves what tells whether the locals that a block names still have their values.
	pub fn prepare_lives(&mut self, block: &Block) {
		let function = self.function;
		for statement in block.all_statements() {
			let local = match statement {
				Statement::Defer { local, .. } => *local,
				Statement::Drop {
					local,
					destructor: Some(_),
					..
				} => *local,
				Statement::Finalize { place, .. } if owns_whole(function, place) => place.local,
				_ => continue,
			};
			if !self.lives.live.contains_key(&local) {
				let name = format!("{} is live", function.local(local).name);
				let slot = self.writer.slot(&name, &Type::Boolean);
				self.lives.live.insert(local, slot);
			}
		}
		for operand in block.all_statements().flat_map(Statement::inputs) {
			let Operand::Move(place) = operand else {
				continue;
			};
			let place = field(place);
			let known = self.lives.holes.iter().any(|(hole, _)| *hole == place);
			if !place.path.is_empty() && !known && self.lives.live.contains_key(&place.local) {
				let name = format!("hole {}", self.lives.holes.len());
				let slot = self.writer.pointer_slot(&name);
				self.lives.holes.push((place, slot));
			}
		}
	}

	/// Remembers that a place received a value.
	pub fn filled(&mut self, place: &Place) {
		if place.path.is_empty() {
			self.set_live(place.local, true);
			self.holdings.set(place.local, Held::Value);
		}
		for (_, slot) in self.holes(place) {
			self.writer.store(&Word::null(), &slot);
		}
	}

	pub fn set_live(&mut self, local: LocalId, live: bool) {
		if let Some(slot) = self.lives.live.get(&local) {
			self.writer.store(&Word::boolean(live), slot);
		}
	}

	/// Remembers that the value of a place moved away. A narrower owner can leave a part of it.
	pub fn emptied(&mut self, place: &Place) -> Result<()> {
		let place = field(place);
		if place.path.is_empty() {
			self.set_live(place.local, false);
			self.holdings.set(place.local, Held::Unknown);
		} else if let Some((_, slot)) = self.lives.holes.iter().find(|(hole, _)| *hole == place) {
			let slot = slot.clone();
			let (address, _) = self.designate(&place)?;
			self.writer.store(&address, &slot);
		}
		Ok(())
	}

	/// The holes at a place or below it.
	fn holes(&self, place: &Place) -> Vec<(Place, Word)> {
		(self.lives.holes.iter())
			.filter(|(hole, _)| hole.local == place.local && hole.path.starts_with(&place.path))
			.cloned()
			.collect()
	}

	/// Runs `write` while the destructors know the holes of a place.
	fn with_holes(
		&mut self,
		place: &Place,
		write: impl FnOnce(&mut Self) -> Result<()>,
	) -> Result<()> {
		let holes = self.holes(place);
		for (hole, slot) in &holes {
			let address = self.writer.load(Machine::Pointer, slot);
			let name = self.stored_type(hole).to_string();
			let name = self.writer.module.literal(&name);
			self.writer.call(&runtime::ADD_HOLE, &[address, name]);
		}
		write(self)?;
		if !holes.is_empty() {
			let count = Word::new(WORD, holes.len());
			self.writer.call(&runtime::REMOVE_HOLES, &[count]);
		}
		Ok(())
	}

	/// Empties a local whose value has another owner or none.
	pub fn clear_local(&mut self, local: LocalId) {
		let layout = Layout::of(&self.function.local(local).value_type);
		if layout.managed {
			let slot = self.address(local);
			match self.is_followed(local) {
				true => self.writer.clear_slot(&slot, layout.size),
				false => self.writer.clear(&slot, layout.size),
			}
		}
		self.vacate(local);
	}

	/// Remembers that a local holds nothing to release.
	pub fn vacate(&mut self, local: LocalId) {
		if self.is_followed(local) {
			self.holdings.set(local, Held::Nothing);
		}
	}

	/// Gives back the blocks of what a local still holds.
	pub fn release_local(&mut self, local: LocalId) -> Result<()> {
		let slot = self.address(local);
		match self.holdings.of(local) {
			Held::Nothing => return Ok(()),
			Held::Unknown => self.writer.doubt(&slot),
			Held::Value => {}
		}
		(self.writer).release(&self.function.local(local).value_type, &slot)
	}

	/// Ends the value of a local, if it still has one.
	pub fn destroy_local(&mut self, local: LocalId, destructor: FunctionId) -> Result<()> {
		if self.holdings.of(local) == Held::Nothing {
			return Ok(());
		}
		let slot = &self.lives.live[&local];
		let live = self.writer.load(BOOLEAN, slot);
		self.choose(&live, |body, live| {
			if !live {
				return Ok(());
			}
			body.set_live(local, false);
			let place = Place::from(local);
			body.with_holes(&place, |body| {
				let address = body.address(local);
				body.writer.destroy(destructor, &address)
			})
		})
	}

	/// The statement `drop`: the memory goes back at once.
	pub fn drop_local(&mut self, local: LocalId, destructor: Option<FunctionId>) -> Result<()> {
		match destructor {
			Some(destructor) => self.destroy_local(local, destructor)?,
			None => self.set_live(local, false),
		}
		self.release_local(local)?;
		self.clear_local(local);
		Ok(())
	}

	/// Runs a destructor for the value of a place, which something else replaces or releases.
	pub fn finalize(&mut self, place: &Place, destructor: FunctionId) -> Result<()> {
		if owns_whole(self.function, place) {
			return self.destroy_local(place.local, destructor);
		}
		self.with_holes(place, |body| {
			body.if_present(place, |body, address, _| {
				body.writer.destroy(destructor, address)
			})
		})
	}

	/// Leaves the value of a place to the destructor of the whole one.
	pub fn defer_child(&mut self, place: &Place, destructor: FunctionId) -> Result<()> {
		let expected = &self.writer.module.program.function(destructor).locals[0].value_type;
		self.if_present(place, |body, address, stored| {
			let Some(address) = body.writer.alternative(address, stored, expected) else {
				return unsupported(format_args!("a child {expected} in {stored}"));
			};
			let destructor = TypeFunction::Destroy(destructor, address.machine);
			let destructor = body.writer.type_function(destructor)?;
			(body.writer).call(&runtime::DEFER_CHILD, &[destructor, address]);
			Ok(())
		})
	}

	/// Runs `write` with the address of a value, unless it is `none` or was moved away.
	fn if_present(
		&mut self,
		place: &Place,
		mut write: impl FnMut(&mut Self, &Word, &'a Type) -> Result<()>,
	) -> Result<()> {
		let (address, stored) = self.designate(place)?;
		let name = self.writer.module.literal(&stored.to_string());
		let mut absent = (self.writer).compute(&runtime::IS_HOLE, &[address.clone(), name]);
		if stored.has_none() {
			let is_none = self.writer.holds(stored, &address, Kind::None);
			absent = (self.writer).result(BOOLEAN, format_args!("or {absent}, {}", is_none.name));
		}
		self.choose(&absent, |body, absent| match absent {
			true => Ok(()),
			false => write(body, &address, stored),
		})
	}
}

impl Writer<'_, '_> {
	/// Runs a destructor for the value at an address.
	fn destroy(&mut self, destructor: FunctionId, address: &Word) -> Result<()> {
		let function = TypeFunction::Destroy(destructor, address.machine);
		self.call_type_function(function, &[address])
	}

	/// The body of `TypeFunction::Destroy`: calls the destructor for the value at an address.
	pub fn destroy_parts(&mut self, destructor: FunctionId, address: &Word) -> Result<()> {
		let function = self.module.program.function(destructor);
		let argument = match Layout::of(&function.locals[0].value_type).scalar {
			Some(machine) => self.load(machine, address),
			None => address.clone(),
		};
		// It gives nothing and cannot fail.
		let slots = Slots {
			environment: Word::null(),
			result: Word::null(),
			error: Word::null(),
		};
		let arguments = [argument];
		let convention = self.callee(destructor, &arguments)?;
		self.emit(convention.call(slots, arguments));
		Ok(())
	}
}

/// The field or the item that a move empties, whatever view of it the program had.
fn field(place: &Place) -> Place {
	let mut place = place.clone();
	while (place.path.last()).is_some_and(|step| step.is_narrowing()) {
		place.path.pop();
	}
	place
}

/// Whether a place is a local that owns its value.
fn owns_whole(function: &Function, place: &Place) -> bool {
	place.path.is_empty() && function.local(place.local).ownership == Ownership::Owned
}
