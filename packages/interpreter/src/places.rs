//! The places of a program: where the value of a local, a field or an item is stored, and who
//! borrows it. A borrower reads and writes the storage of the owner, so the activations of
//! several tasks see each change at once.

use std::cell::RefCell;
use std::mem::replace;
use std::ops::Range;
use std::rc::Rc;

use fa_ir::{Kind, LocalId, ModuleId, Operand, Ownership, PathStep, Place, Record, Type};

use crate::{Datum, Frame, Metered, Slots};

/// The locals of an activation. A reference from another one keeps them reachable.
pub(super) type Locals<'run> = RefCell<Vec<Option<Datum<'run>>>>;

/// A place found once. It stays the same when the indices that selected it change.
#[derive(Clone)]
pub(super) struct Reference<'run> {
	locals: Rc<Locals<'run>>,
	slot: usize,
	path: Vec<Step<'run>>,
	/// The items or the text that a view selects.
	pub(super) view: Option<Range<usize>>,
	/// Whether the borrower sees the place in another type than its owner.
	converts: bool,
}

impl<'run> Reference<'run> {
	/// A place of its own for a value, which lasts as long as its borrowers.
	pub(super) fn to(value: Datum<'run>) -> Self {
		Self {
			locals: Rc::new(RefCell::new(vec![Some(value)])),
			slot: 0,
			path: Vec::new(),
			view: None,
			converts: false,
		}
	}

	/// A field of the record that this place of its own holds.
	pub(super) fn field(&self, position: usize) -> Datum<'run> {
		let locals = self.locals.borrow();
		let Some(Datum::Record(_, fields)) = &locals[self.slot] else {
			unreachable!("validated contents")
		};
		fields.value[position].clone()
	}
}

/// A field, member data or an item, by its position in the value that holds it.
#[derive(Clone)]
pub(super) struct Step<'run> {
	shape: &'run Type,
	position: usize,
	/// The position of a table entry shifts when another key is removed. An array item, by
	/// contrast, stays at its index for the life of a borrow.
	key: Option<Datum<'run>>,
}

impl PartialEq for Step<'_> {
	fn eq(&self, other: &Self) -> bool {
		match (&self.key, &other.key) {
			(Some(key), Some(other)) => Datum::equal((key, other, false), true),
			_ => self.position == other.position,
		}
	}
}

/// What a selection adds to its owner.
#[derive(Clone)]
pub(super) struct Selected<'run> {
	path: Vec<Step<'run>>,
	view: Option<Range<usize>>,
}

impl Selected<'_> {
	/// The first position counts from the start of the owner, which can itself be a view.
	fn moved(mut self, by: impl Fn(usize) -> usize) -> Self {
		if let Some(step) = self.path.first_mut() {
			step.position = by(step.position);
		} else if let Some(view) = &mut self.view {
			*view = by(view.start)..by(view.end);
		}
		self
	}
}

/// The value of a place, read where it is stored.
struct Found<'a, 'run> {
	value: &'a Datum<'run>,
	view: Option<Range<usize>>,
	converts: bool,
}

/// What the search of a place meets on its way.
enum Visit<'a, 'run> {
	/// A borrowed place continues in the storage of its owner.
	Enter(&'a Reference<'run>),
	Step(&'run Type, &'a Slots<'run>, usize),
}

impl<'run> Frame<'run> {
	pub(super) fn set(&self, local: LocalId, value: Option<Datum<'run>>) {
		self.locals.borrow_mut()[local.index()] = value;
	}

	pub(super) fn is_assigned(&self, local: LocalId) -> bool {
		self.locals.borrow()[local.index()].is_some()
	}

	pub(super) fn is_view(&self, place: &Place) -> bool {
		self.function.local(place.local).ownership == Ownership::View
	}

	fn is_borrowed(&self, local: LocalId) -> bool {
		matches!(self.locals.borrow()[local.index()], Some(Datum::Live(_)))
	}

	/// An absent designation has no storage. A place containing `none`
	/// still has a path and can be assigned a value.
	fn absent(&self, local: LocalId) -> bool {
		self.function.is_reference(local) && !self.is_borrowed(local)
	}

	pub(super) fn clear_reference(&self, local: LocalId) -> Result<(), i32> {
		let declared = &self.function.local(local).value_type;
		if !declared.has_none() {
			return Err(self.outside(&Datum::None, declared));
		}
		self.set(local, Some(Datum::None));
		Ok(())
	}

	pub(super) fn borrow(&self, local: LocalId, place: &Place) -> Result<(), i32> {
		if self.absent(place.local) {
			return self.clear_reference(local);
		}
		let (reference, ()) = self.designate(place, |_| Ok(()))?;
		self.bind(local, reference)
	}

	/// Checks the promised bounds and member even for an unused alias.
	fn bind(&self, local: LocalId, reference: Reference<'run>) -> Result<(), i32> {
		let declared = &self.function.local(local).value_type;
		let value = self.follow(&reference)?;
		if matches!(value, Datum::None) && !declared.has_none() {
			return Err(self.outside(&value, declared));
		}
		self.set(local, Some(Datum::Live(Rc::new(reference))));
		Ok(())
	}

	/// What a borrower receives for a place, or `none` when it designates nothing.
	pub(super) fn lend(&self, place: &Place, expected: &Type) -> Result<Datum<'run>, i32> {
		if self.absent(place.local) {
			return Ok(Datum::None);
		}
		// The items of a gathered list are already lent one by one.
		let (mut reference, list) = self.designate(place, |value| {
			Ok(value.is_gathered().then(|| value.clone()))
		})?;
		reference.converts |= place.value_type(self.function) != Some(expected);
		Ok(list.unwrap_or_else(|| Datum::Live(Rc::new(reference))))
	}

	/// Shares the storage of a local with every function that names the module value.
	pub(super) fn expose(&self, local: LocalId, module: ModuleId) -> Result<(), i32> {
		let (reference, ()) = self.designate(&local.into(), |_| Ok(()))?;
		let mut modules = self.shared.modules.borrow_mut();
		modules.insert(module, Rc::new(reference));
		Ok(())
	}

	pub(super) fn module(&self, module: ModuleId) -> Result<Rc<Reference<'run>>, i32> {
		let modules = self.shared.modules.borrow();
		let reference = modules.get(&module).cloned();
		reference.ok_or_else(|| self.run.stop("uninitialized module value"))
	}

	pub(super) fn selection(&self, source: &fa_ir::Selected) -> Result<Datum<'run>, i32> {
		let guard = source.guard.as_ref().map(|guard| self.read(guard));
		if self.absent(source.place.local)
			|| matches!(guard.transpose()?, Some(Datum::Boolean(false)))
		{
			return Ok(Datum::Selection(None));
		}
		let (owner, ()) = self.designate(&source.owner, |_| Ok(()))?;
		let (selected, ()) = self.designate(&source.place, |_| Ok(()))?;
		if !Rc::ptr_eq(&owner.locals, &selected.locals)
			|| owner.slot != selected.slot
			|| !selected.path.starts_with(&owner.path)
		{
			return Err(self.internal_error("selection outside its owner"));
		}
		let start = owner.view.map_or(0, |view| view.start);
		let below = Selected {
			path: selected.path[owner.path.len()..].to_vec(),
			view: selected.view,
		};
		let below = below.moved(|position| position - start);
		Ok(Datum::Selection(Some(Rc::new(below))))
	}

	/// The slot that a place goes through in a pool.
	pub(super) fn slot_of(&self, pool: &Place, item: &Place) -> Result<i128, i32> {
		let (pool, ()) = self.designate(pool, |_| Ok(()))?;
		let (item, ()) = self.designate(item, |_| Ok(()))?;
		let is_inside = Rc::ptr_eq(&pool.locals, &item.locals)
			&& pool.slot == item.slot
			&& item.path.starts_with(&pool.path);
		match item.path.get(pool.path.len()) {
			Some(step) if is_inside => Ok(step.position as i128),
			_ => Err(self.internal_error("an item outside its pool")),
		}
	}

	pub(super) fn resolve_selection(
		&self,
		local: LocalId,
		owner: &Place,
		selection: &Operand,
	) -> Result<(), i32> {
		let Datum::Selection(selected) = self.read(selection)? else {
			unreachable!("validated selection")
		};
		let Some(selected) = selected else {
			return self.clear_reference(local);
		};
		let (mut reference, ()) = self.designate(owner, |_| Ok(()))?;
		let start = reference.view.map_or(0, |view| view.start);
		let below = Rc::unwrap_or_clone(selected).moved(|position| start + position);
		reference.path.extend(below.path);
		reference.view = below.view;
		self.bind(local, reference)
	}

	/// Finds the storage of a place, and gives what `then` reads in its value.
	pub(super) fn designate<T>(
		&self,
		place: &Place,
		then: impl FnOnce(&Datum<'run>) -> Result<T, i32>,
	) -> Result<(Reference<'run>, T), i32> {
		let mut reference = Reference {
			locals: self.locals.clone(),
			slot: place.local.index(),
			path: Vec::with_capacity(place.path.len()),
			view: None,
			converts: false,
		};
		let mut visit = |visit: Visit<'_, 'run>| match visit {
			Visit::Enter(entered) => {
				reference.locals = entered.locals.clone();
				reference.slot = entered.slot;
				reference.path.clear();
			}
			Visit::Step(shape, slots, position) => {
				let key = shape.key().map(|_| slots[position].key(shape).clone());
				reference.path.push(Step {
					shape,
					position,
					key,
				});
			}
		};
		let (view, converts, result) = self.locate(place, &mut visit, |found| {
			Ok((found.view, found.converts, then(found.value)?))
		})?;
		reference.view = view;
		reference.converts = converts;
		Ok((reference, result))
	}

	/// Changes a place designated just before: its positions are verified, then each shared
	/// storage on the way is detached.
	fn change<T>(
		&self,
		reference: &Reference<'run>,
		change: impl FnOnce(&mut Datum<'run>) -> Result<T, i32>,
	) -> Result<T, i32> {
		let mut locals = reference.locals.borrow_mut();
		let mut destination = locals[reference.slot].as_mut().expect("verified path");
		for step in &reference.path {
			let Datum::Record(_, record) = destination else {
				unreachable!("verified path")
			};
			let slots = &mut self.run.make_mut(record)?.value;
			if let Some(defaults) = &mut slots.defaults {
				defaults[step.position] = false;
			}
			destination = &mut slots[step.position];
		}
		change(destination)
	}

	pub(super) fn change_items<T>(
		&self,
		reference: &Reference<'run>,
		change: impl FnOnce(&mut Metered<'run, Slots<'run>>) -> Result<T, i32>,
	) -> Result<T, i32> {
		self.change(reference, |value| {
			let Datum::Record(_, items) = value else {
				unreachable!("verified items")
			};
			change(self.run.make_mut(items)?)
		})
	}

	pub(super) fn commit(&self, place: &Place, value: Datum<'run>) -> Result<(), i32> {
		if self.absent(place.local) {
			return Err(self.internal_error("write through an absent reference"));
		}
		if place.path.is_empty() {
			let slot = &mut self.locals.borrow_mut()[place.local.index()];
			if !matches!(slot, Some(Datum::Live(_))) {
				*slot = Some(value);
				return Ok(());
			}
		}
		let (reference, ()) = self.designate(place, |_| Ok(()))?;
		let previous = self.change(&reference, |slot| Ok(replace(slot, value)))?;
		drop(previous);
		Ok(())
	}

	pub(super) fn release_moves(&self, inputs: &[Operand]) -> Result<(), i32> {
		for operand in inputs {
			if let Operand::Move(place) = operand {
				let is_whole = place.path.is_empty();
				if is_whole && self.function.local(place.local).ownership == Ownership::Owned {
					self.set(place.local, None);
				} else {
					// The hole is invisible to Fa reads. The enclosing
					// destructor skips it until the field is initialized, and
					// a lent place receives its next value.
					self.commit(place, Datum::None)?;
				}
			}
		}
		Ok(())
	}

	/// Reading a place shares its value. A view copies the part that it selects.
	pub(super) fn load(&self, place: &Place) -> Result<Datum<'run>, i32> {
		// Most reads take a whole local, which needs no search.
		if place.path.is_empty() {
			let locals = self.locals.borrow();
			let value = locals[place.local.index()].as_ref();
			let value = value.expect("assigned before read");
			if !matches!(value, Datum::Live(_)) && !value.is_gathered() {
				return Ok(value.clone());
			}
		}
		self.load_visited(place, &mut |_| {})
	}

	/// Also tells whether the last step reads a field that the program left to its default.
	pub(super) fn load_field(&self, place: &Place) -> Result<(Datum<'run>, bool), i32> {
		let mut defaulted = false;
		let field = self.load_visited(place, &mut |visit| {
			if let Visit::Step(_, slots, position) = visit {
				defaulted = slots.is_default(position);
			}
		})?;
		Ok((field, defaulted))
	}

	fn load_visited(
		&self,
		place: &Place,
		visit: &mut dyn FnMut(Visit<'_, 'run>),
	) -> Result<Datum<'run>, i32> {
		let (value, converts) = self.locate(place, visit, |found| {
			let value = match (found.view, found.value) {
				(None, value) => value.clone(),
				(Some(range), Datum::Text(text)) => {
					self.text(range.len(), || text.value[range].to_vec())?
				}
				(Some(range), Datum::Record(shape, items)) => {
					self.record(shape, items.value[range].iter().cloned().map(Ok))?
				}
				_ => unreachable!("checked view"),
			};
			Ok((value, found.converts))
		})?;
		if converts || value.is_gathered() {
			let seen = place.value_type(self.function).expect("validated place");
			return self.project(value, seen);
		}
		Ok(value)
	}

	pub(super) fn follow(&self, reference: &Reference<'run>) -> Result<Datum<'run>, i32> {
		let locals = reference.locals.borrow();
		self.walk(reference, &locals, &mut |_| {}).cloned()
	}

	fn walk<'a>(
		&self,
		reference: &Reference<'run>,
		locals: &'a [Option<Datum<'run>>],
		visit: &mut dyn FnMut(Visit<'a, 'run>),
	) -> Result<&'a Datum<'run>, i32> {
		let mut value = (locals[reference.slot].as_ref()).expect("an owner outlives its borrowers");
		for step in &reference.path {
			let (shape, record) = self.aggregate(value, step.shape)?;
			let position = match &step.key {
				Some(key) => (key.key_index(shape, record))
					.ok_or_else(|| self.internal_error("missing borrowed key"))?,
				None if step.position < record.len() => step.position,
				None => {
					let (index, length) = (step.position, record.len());
					return Err(self.outside_items(index, length, "an array", "items"));
				}
			};
			visit(Visit::Step(shape, record, position));
			value = &record[position];
		}
		Ok(value)
	}

	/// Follows a place to its value. The alternative and the bounds are verified at every step,
	/// for reads and writes alike.
	fn locate<T>(
		&self,
		place: &Place,
		visit: &mut dyn FnMut(Visit<'_, 'run>),
		then: impl FnOnce(Found<'_, 'run>) -> Result<T, i32>,
	) -> Result<T, i32> {
		let locals = self.locals.borrow();
		let start = Found {
			value: (locals[place.local.index()].as_ref()).expect("assigned before read"),
			view: None,
			converts: false,
		};
		let declared = &self.function.local(place.local).value_type;
		self.descend(start, declared, &place.path, visit, then)
	}

	fn descend<T>(
		&self,
		mut found: Found<'_, 'run>,
		mut value_type: &'run Type,
		path: &[PathStep],
		visit: &mut dyn FnMut(Visit<'_, 'run>),
		then: impl FnOnce(Found<'_, 'run>) -> Result<T, i32>,
	) -> Result<T, i32> {
		for (index, step) in path.iter().enumerate() {
			if let Datum::Live(reference) = found.value {
				let converts = found.converts;
				return self.enter(reference, converts, value_type, &path[index..], visit, then);
			}
			let (shape, selected) = step.resolve(value_type).expect("validated path");
			if let Datum::Cell(_, contents) = found.value {
				let path = &path[index + 1..];
				return self.enter(contents, found.converts, selected, path, visit, then);
			}
			if step.is_narrowing() {
				self.aggregate(found.value, selected)?;
			} else if let PathStep::View(bounds) = step {
				found.view = Some(self.viewed(&found, selected, bounds)?);
			} else {
				let (actual, record, position) = match step {
					PathStep::Position(position) => {
						self.field(found.value, shape, position - shape.offset)?
					}
					PathStep::Shared { tags, name } => {
						let Kind::Tagged(tag) = found.value.kind() else {
							return Err(self.outside(found.value, value_type));
						};
						if !tags.iter().any(|allowed| allowed == tag) {
							return Err(self.outside(found.value, value_type));
						}
						let carrier = value_type.tagged(tag).expect("validated tag");
						let (actual, payload) = self.aggregate(found.value, carrier.value_type)?;
						visit(Visit::Step(actual, payload, 0));
						let (object, index) =
							(value_type.tagged_field(tag, name)).expect("validated shared field");
						self.field(&payload[0], object, index)?
					}
					PathStep::Index(operand) | PathStep::Byte(operand) => {
						let (actual, record) = self.aggregate(found.value, shape.value_type)?;
						let position = match found.view.take() {
							Some(range) => {
								range.start + self.array_index(operand, range.len(), false)?
							}
							None => self.array_index(operand, record.len(), false)?,
						};
						(actual, record, position)
					}
					_ => unreachable!("handled above"),
				};
				if matches!(record[position], Datum::Free) {
					return Err(self.internal_error("no item in the slot"));
				}
				visit(Visit::Step(actual, record, position));
				found.value = &record[position];
			}
			value_type = selected;
		}
		if let Datum::Live(reference) = found.value {
			return self.enter(reference, found.converts, value_type, &[], visit, then);
		}
		then(found)
	}

	/// Goes on in the storage of the owner.
	fn enter<T>(
		&self,
		reference: &Reference<'run>,
		converts: bool,
		value_type: &'run Type,
		path: &[PathStep],
		visit: &mut dyn FnMut(Visit<'_, 'run>),
		then: impl FnOnce(Found<'_, 'run>) -> Result<T, i32>,
	) -> Result<T, i32> {
		visit(Visit::Enter(reference));
		let locals = reference.locals.borrow();
		let found = Found {
			value: self.walk(reference, &locals, visit)?,
			view: reference.view.clone(),
			converts: converts || reference.converts,
		};
		self.descend(found, value_type, path, visit, then)
	}

	/// The position of a field in the actual value, whose fields can be in another order than
	/// those that the borrower sees.
	fn field<'a>(
		&self,
		value: &'a Datum<'run>,
		shape: Record<'_>,
		index: usize,
	) -> Result<(&'run Type, &'a Slots<'run>, usize), i32> {
		let (actual, record) = self.aggregate(value, shape.value_type)?;
		let fields = actual.fields().expect("record fields");
		let position = shape.fields[index].position_in(fields, index);
		Ok((actual, record, position.expect("accepted field")))
	}

	fn viewed(
		&self,
		found: &Found<'_, 'run>,
		selected: &Type,
		bounds: &[Operand; 2],
	) -> Result<Range<usize>, i32> {
		let size = match found.value {
			Datum::Text(text) => text.value.len(),
			Datum::Record(_, items) => items.value.len(),
			_ => return Err(self.outside(found.value, selected)),
		};
		let range = found.view.clone().unwrap_or(0..size);
		let start = self.array_index(&bounds[0], range.len(), true)?;
		let end = self.array_index(&bounds[1], range.len(), true)?;
		if start > end {
			return Err(self.internal_error("reversed view bounds"));
		}
		Ok(range.start + start..range.start + end)
	}

	pub(super) fn aggregate<'a>(
		&self,
		value: &'a Datum<'run>,
		expected: &Type,
	) -> Result<(&'run Type, &'a Slots<'run>), i32> {
		match value {
			Datum::Record(actual, record) if actual.kind() == expected.kind() => {
				Ok((actual, &record.value))
			}
			_ => Err(self.outside(value, expected)),
		}
	}
}
