//! The local references of the IR: `design/native-code.md`, section 5.
//!
//! A reference holds the address of a place. A view of a string or of an array has no place, so
//! its reference holds the value too, and its own address.

use fa_ir::{Kind, LocalId, Operand, PathStep, Place, Selected, Selection, Type};

use crate::calls::Ending;
use crate::function::Body;
use crate::layout::{Layout, SELECTED, VIEW_OFFSET, has_views};
use crate::llvm::{BOOLEAN, Machine, Word};
use crate::module::Writer;
use crate::type_functions::{Transfer, part};
use crate::unsupported::{Result, unsupported};

#[derive(Clone)]
pub struct Reference<'a> {
	/// The slot of the address, null for a reference to nothing. When the place itself can hold
	/// `none`, a reference to nothing designates a constant `none`.
	address: Word,
	/// Whether the address is that of a row. A reference keeps to one collection, so its first place
	/// tells it.
	machine: Machine,
	/// The type of what stands in the place. That of the local can add `none`, or leave out
	/// alternatives that the value does not have.
	stored: &'a Type,
	/// The slot of a view, when the reference can designate one.
	view: Option<Word>,
}

/// What a place designates.
enum Target<'a> {
	/// The address of a storage and its type.
	Place(Word, &'a Type),
	/// The address of the contents of a value that its reader copies.
	View(Word),
}

/// In a selection: a view, which follows. Zero selects nothing, a positive number is an address
/// and another negative one is the complement of an offset in the owner.
const VIEW: i64 = i64::MIN;

impl<'a> Body<'_, 'a> {
	/// The address of what a local designates or holds, and the type of what stands there.
	pub fn storage(&mut self, local: LocalId) -> (Word, &'a Type) {
		match self.references.get(&local) {
			Some(reference) => {
				let address = self.writer.load(reference.machine, &reference.address);
				(address, reference.stored)
			}
			None => {
				let value_type = &self.function.local(local).value_type;
				(self.address(local), value_type)
			}
		}
	}

	/// The slots of a reference: that of the address, and that of a view.
	pub fn reference_slots(&self, local: LocalId) -> Option<(Word, Option<Word>)> {
		let reference = self.references.get(&local)?;
		Some((reference.address.clone(), reference.view.clone()))
	}

	/// The type of what stands in a place.
	pub fn stored_type(&self, place: &Place) -> &'a Type {
		match self.references.get(&place.local) {
			Some(reference) if place.path.is_empty() => reference.stored,
			_ => place.value_type(self.function).expect("validated place"),
		}
	}

	/// The value of an optional reference whose place cannot hold `none`. It shares the blocks of
	/// the place.
	pub fn read_optional(
		&mut self,
		address: &Word,
		stored: &Type,
		declared: &Type,
	) -> Result<Word> {
		let slot = self.writer.temporary(declared);
		(self.writer).lend_value(stored, address, declared, &slot)?;
		Ok(slot)
	}

	/// Declares a reference that will designate places like this one.
	pub fn declare_alias(&mut self, local: LocalId, place: &Place) {
		let declared = &self.function.local(local).value_type;
		let source = self.stored_type(place);
		let stored = match (source, declared.kind()) {
			(Type::Union(_), Some(kind)) => part(source, kind),
			_ => source,
		};
		let can_view = match place.path.last() {
			Some(step) => matches!(step, PathStep::View(_)),
			None => (self.references.get(&place.local)).is_some_and(|from| from.view.is_some()),
		};
		self.declare_reference(local, stored, can_view);
	}

	/// An optional parameter becomes a reference to the place that it receives.
	pub fn receive_present(&mut self, local: LocalId, place: &Word, is_row: bool) {
		let declared = &self.function.local(local).value_type;
		let stored = self.writer.module.overview.present(declared);
		self.declare_reference(local, stored.expect("a present place"), false);
		self.writer.store(place, &self.references[&local].address);
		let machine = match is_row {
			true => Machine::Row,
			false => Machine::Pointer,
		};
		self.holds_address_of(local, machine);
	}

	/// Declares a reference that a selection gives.
	pub fn declare_selected(&mut self, local: LocalId, selection: &Operand) {
		let selection = self.selection_type(selection);
		self.declare_reference(local, &selection.item, has_views(&selection.item));
	}

	fn selection_type(&self, selection: &Operand) -> &'a Selection {
		let place = selection.place().expect("a selection is not a constant");
		let Some(Type::Selection(selection)) = place.value_type(self.function) else {
			unreachable!("validated selection");
		};
		selection
	}

	fn declare_reference(&mut self, local: LocalId, stored: &'a Type, can_view: bool) {
		let view = can_view.then(|| {
			let contents = self.writer.temporary(stored.unfold());
			self.writer.enclose(stored, contents)
		});
		// The string of a view belongs to the reference.
		if let (Some(slot), Type::String) = (&view, stored) {
			self.writer.clear(slot, Layout::of(stored).size);
			self.at_exit(Ending::Release(stored, slot.clone()));
		}
		let name = &self.function.local(local).name;
		let reference = Reference {
			address: (self.writer).pointer_slot(name),
			machine: Machine::Pointer,
			stored,
			view,
		};
		self.references.insert(local, reference);
	}

	/// Makes a reference designate a place, or nothing when the guard is false.
	pub fn point(&mut self, local: LocalId, place: &Place, guard: Option<&Operand>) -> Result<()> {
		let Some(guard) = guard else {
			return self.point_to(local, place);
		};
		let guard = self.read(guard, &Type::Boolean)?;
		self.choose(&guard, |body, present| {
			if present {
				return body.point_to(local, place);
			}
			body.point_nowhere(local);
			Ok(())
		})
	}

	pub fn point_nowhere(&mut self, local: LocalId) {
		let Reference {
			address, stored, ..
		} = self.references[&local].clone();
		let nowhere = self.nowhere(stored);
		self.writer.store(&nowhere, &address);
	}

	/// What a reference to nothing holds.
	fn nowhere(&mut self, stored: &Type) -> Word {
		if stored.has_none() {
			self.writer.module.none(stored)
		} else {
			Word::null()
		}
	}

	fn point_to(&mut self, local: LocalId, place: &Place) -> Result<()> {
		let Reference {
			address,
			stored,
			view: slot,
			..
		} = self.references[&local].clone();
		self.each_target(place, |body, target| {
			let designated = match (target, &slot) {
				(Target::Place(place, source), _) => body.narrow(place, source, stored)?,
				(Target::View(view), Some(slot)) => {
					body.keep_view(stored, &view, slot)?;
					slot.clone()
				}
				(Target::View(_), None) => return unsupported("a reference that becomes a view"),
			};
			body.writer.store(&designated, &address);
			body.holds_address_of(local, designated.machine);
			Ok(())
		})
	}

	fn holds_address_of(&mut self, local: LocalId, machine: Machine) {
		let reference = self
			.references
			.get_mut(&local)
			.expect("a declared reference");
		reference.machine = machine;
	}

	/// Runs `write` for what a place designates. The program decides whether a reference
	/// designates a view, so `write` then runs for both.
	fn each_target(
		&mut self,
		place: &Place,
		mut write: impl FnMut(&mut Self, Target<'a>) -> Result<()>,
	) -> Result<()> {
		if let Some(PathStep::View(_)) = place.path.last() {
			let (view, stored) = self.designate(place)?;
			let (_, contents) = self.writer.open(stored, &view);
			return write(self, Target::View(contents));
		}
		let (address, stored) = self.designate(place)?;
		let reference = self.references.get(&place.local);
		let view = reference.and_then(|reference| reference.view.clone());
		let (Some(view), true) = (view, place.path.is_empty()) else {
			return write(self, Target::Place(address, stored));
		};
		let is_view =
			(self.writer).result(BOOLEAN, format_args!("icmp eq {address}, {}", view.name));
		self.choose(&is_view, |body, is_view| {
			let target = match is_view {
				true => Target::View(body.writer.open(stored, &view).1),
				false => Target::Place(address.clone(), stored),
			};
			write(body, target)
		})
	}

	/// Replaces the view of a reference by the contents at an address.
	fn keep_view(&mut self, value_type: &Type, view: &Word, slot: &Word) -> Result<()> {
		let (value_type, slot) = self.writer.open(value_type, slot);
		let new = self.writer.temporary(value_type);
		self.copy_view(value_type, view, &new)?;
		if let Type::String = value_type {
			self.writer.release(value_type, &slot)?;
		}
		(self.writer).copy_bytes(&new, &slot, Layout::of(value_type).size);
		Ok(())
	}

	/// Another holder of a view: of the string that it is, or of the items that it shows.
	fn copy_view(&mut self, value_type: &Type, view: &Word, target: &Word) -> Result<()> {
		let transfer = match value_type {
			Type::String => Transfer::Copy,
			_ => Transfer::Lend,
		};
		(self.writer).transfer(transfer, value_type, view, value_type, target)
	}

	/// The address of a value in the type of a reference, from that of its place. A place that holds
	/// `none` is nothing for a reference to the rest.
	fn narrow(&mut self, address: Word, source: &Type, stored: &Type) -> Result<Word> {
		let Some(place) = self.writer.alternative(&address, source, stored) else {
			return unsupported(format_args!("a reference to {stored} in {source}"));
		};
		if !source.has_none() || stored.has_none() {
			return Ok(place);
		}
		let is_none = self.writer.holds(source, &address, Kind::None);
		let present = format!("select {is_none}, ptr null, {place}");
		Ok(self.writer.result(Machine::Pointer, present))
	}

	/// Writes the selection of a place, or of nothing.
	pub fn select(&mut self, selected: Option<&Selected>, to: &Type, target: &Word) -> Result<()> {
		let Type::Selection(selection) = to else {
			unreachable!("validated selection")
		};
		self.writer.clear(target, Layout::of(to).size);
		let Some(selected) = selected else {
			return Ok(());
		};
		let Some(guard) = &selected.guard else {
			return self.select_place(selected, selection, target);
		};
		let guard = self.read(guard, &Type::Boolean)?;
		self.choose(&guard, |body, present| match present {
			true => body.select_place(selected, selection, target),
			false => Ok(()),
		})
	}

	fn select_place(
		&mut self,
		selected: &Selected,
		selection: &Selection,
		target: &Word,
	) -> Result<()> {
		let owner = self.selection_owner(&selected.owner, selection)?;
		let item = &selection.item;
		self.each_target(&selected.place, |body, designated| match designated {
			Target::Place(place, source) => {
				let place = body.narrow(place, source, item)?;
				let place = match stands_in_block(selection) || goes_through_block(selected) {
					true => (body.writer)
						.result(SELECTED, format_args!("ptrtoint {place} to {SELECTED}")),
					false => body.relative(&place, &owner, Layout::of(&selection.owner).size),
				};
				body.writer.store(&place, target);
				Ok(())
			}
			Target::View(view) => {
				body.writer.store(&Word::new(SELECTED, VIEW), target);
				let target = body.writer.offset(target, VIEW_OFFSET);
				body.copy_view(item.unfold(), &view, &target)
			}
		})
	}

	fn selection_owner(&mut self, owner: &Place, selection: &Selection) -> Result<Word> {
		match self.designate(owner)? {
			(address, stored) if *stored == selection.owner => Ok(address),
			(_, stored) => unsupported(format_args!("a selection in {stored}")),
		}
	}

	/// The place of a selection, which still holds when the bytes of its owner stand elsewhere:
	/// the callee can receive a copy of them, whose blocks stay those of the caller.
	fn relative(&mut self, place: &Word, owner: &Word, size: u64) -> Word {
		let writer = &mut self.writer;
		let [place, owner] = [place, owner]
			.map(|side| writer.result(SELECTED, format_args!("ptrtoint {side} to {SELECTED}")));
		let offset = writer.result(SELECTED, format_args!("sub {place}, {}", owner.name));
		let inside = writer.result(BOOLEAN, format_args!("icmp ult {offset}, {size}"));
		let offset = writer.result(SELECTED, format_args!("xor {offset}, -1"));
		writer.result(SELECTED, format_args!("select {inside}, {offset}, {place}"))
	}

	/// Makes a reference designate the place that a selection gives in its owner.
	pub fn resolve(&mut self, local: LocalId, owner: &Place, selection: &Operand) -> Result<()> {
		let selection_type = self.selection_type(selection);
		let place = selection.place().expect("a selection is not a constant");
		let (selected, _) = self.designate(place)?;
		let owner = self.selection_owner(owner, selection_type)?;
		let Reference {
			address,
			stored,
			view,
			..
		} = self.references[&local].clone();
		let machine = self.writer.module.selected_machine(selection_type);
		self.holds_address_of(local, machine);
		let selected_place = self.writer.load(SELECTED, &selected);
		let designated = self.absolute(&selected_place, &owner, selection_type, stored);
		let Some(slot) = view else {
			self.writer.store(&designated, &address);
			return Ok(());
		};
		let is_view = format!("icmp eq {selected_place}, {VIEW}");
		let is_view = self.writer.result(BOOLEAN, is_view);
		self.choose(&is_view, |body, is_view| {
			if is_view {
				let view = body.writer.offset(&selected, VIEW_OFFSET);
				body.keep_view(stored, &view, &slot)?;
			}
			let designated = if is_view { &slot } else { &designated };
			body.writer.store(designated, &address);
			Ok(())
		})
	}

	/// The address of a selected place, from that of its owner.
	fn absolute(
		&mut self,
		selected: &Word,
		owner: &Word,
		selection: &Selection,
		stored: &Type,
	) -> Word {
		let nowhere = self.nowhere(stored);
		let writer = &mut self.writer;
		let mut place = writer.result(Machine::Pointer, format_args!("inttoptr {selected} to ptr"));
		if !stands_in_block(selection) {
			let offset = writer.result(SELECTED, format_args!("xor {selected}, -1"));
			let inside = writer.result(
				Machine::Pointer,
				format_args!("getelementptr i8, {owner}, {offset}"),
			);
			let is_inside = writer.result(BOOLEAN, format_args!("icmp slt {selected}, 0"));
			let chosen = format!("select {is_inside}, {inside}, {place}");
			place = writer.result(Machine::Pointer, chosen);
		}
		if selection.optional {
			let is_nothing = writer.result(BOOLEAN, format_args!("icmp eq {selected}, 0"));
			let chosen = format!("select {is_nothing}, {nowhere}, {place}");
			place = writer.result(Machine::Pointer, chosen);
		}
		place
	}
}

/// Whether the type of the owner says that a selected place is never inside the owner itself: the
/// items of a collection and the contents of a recursive value stand in a block.
fn stands_in_block(selection: &Selection) -> bool {
	let Selection { owner, item, .. } = selection;
	let has_block = matches!(
		owner,
		Type::Array(..) | Type::Set(_) | Type::Map(_) | Type::Recursive(_)
	);
	has_block && item.unfold() != owner.unfold()
}

/// Whether the path from the owner to a selected place goes through an item.
fn goes_through_block(selected: &Selected) -> bool {
	let Selected { owner, place, .. } = selected;
	place.local == owner.local
		&& (place.path.iter().skip(owner.path.len())).any(|step| matches!(step, PathStep::Index(_)))
}

impl Writer<'_, '_> {
	/// Lends the value at an address in a slot of another type. The address of an optional value
	/// can be null, for a reference to nothing: the slot then holds `none`.
	pub fn lend_value(
		&mut self,
		stored: &Type,
		address: &Word,
		to: &Type,
		slot: &Word,
	) -> Result<()> {
		if stored.has_none() || !to.has_none() {
			return self.transfer(Transfer::Lend, stored, address, to, slot);
		}
		let present = self.result(BOOLEAN, format_args!("icmp ne {address}, null"));
		self.choose(present, |writer, present| match present {
			true => writer.transfer(Transfer::Lend, stored, address, to, slot),
			false => writer.store_empty(&Type::None, to, slot),
		})
	}
}
