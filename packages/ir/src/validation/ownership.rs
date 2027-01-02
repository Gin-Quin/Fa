use std::borrow::Cow;

use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use super::{Rule, Validator};
use crate::walk::Step;
use crate::{FunctionId, LocalId, Operand, Ownership, PathStep, Place, Statement, Type, Value};

/// A borrow of a borrow keeps the original root. Index operands describe
/// the path at binding time. Only that path's shape is needed for writes.
#[derive(Default)]
pub(super) struct Owners {
	references: HashMap<LocalId, Place>,
	/// A projected operand can be observed up to the last use of its
	/// source. Its field positions belong to the projected layout.
	pub(super) views: HashMap<LocalId, Place>,
	/// A dynamic projection keeps the owner for permissions, and the
	/// promised slot type for writes through a guarded selection.
	pub(super) selected: HashMap<LocalId, Type>,
	/// The locals that hold a copy of a module value. Nothing can be selected in the storage of a
	/// copy, which ends before the selection is resolved.
	pub(super) copies: HashSet<LocalId>,
	exposed: HashSet<LocalId>,
	deferred: HashSet<LocalId>,
}

impl Owners {
	pub fn is_reference(&self, local: LocalId) -> bool {
		self.references.contains_key(&local)
	}

	/// A view is an observation of its source as a whole. A reference
	/// into it inherits the lifetime of that observation, even though its
	/// path uses the field positions of the projected type.
	fn invalidated(&self, moved: &Place) -> impl Iterator<Item = LocalId> + '_ {
		let moved = moved.clone();
		self.references
			.iter()
			.chain(&self.views)
			.filter_map(move |(&alias, place)| {
				let source = self.views.get(&place.local);
				let observed = source.is_some() || self.views.contains_key(&alias);
				let path = source.unwrap_or(place);
				(path.local == moved.local
					&& (path.path.starts_with(&moved.path)
						|| observed && moved.path.starts_with(&path.path)))
				.then_some(alias)
			})
	}

	fn root(&self, local: LocalId) -> LocalId {
		self.references
			.get(&local)
			.map_or(local, |place| place.local)
	}

	pub fn resolve<'a>(&self, place: &'a Place) -> Cow<'a, Place> {
		if let Some(owner) = self.references.get(&place.local) {
			let mut result = owner.clone();
			result.path.extend_from_slice(&place.path);
			Cow::Owned(result)
		} else {
			Cow::Borrowed(place)
		}
	}

	/// Whether a place is a view step, which shows a part of its owner and has no slot. A selection
	/// in a view can be one of its items, so only the steps after it count.
	pub fn is_part(&self, place: &Place) -> bool {
		let place = match self.selected.contains_key(&place.local) {
			true => Cow::Borrowed(place),
			false => self.resolve(place),
		};
		let step = (place.path.iter()).rfind(|step| !step.is_narrowing());
		matches!(step, Some(PathStep::View(_)))
	}
}

/// Whether the steps that two places share are the same, whatever the values of their indices: a
/// reference that moved can designate a place that another one names in its own way.
fn is_below(owner: &Place, place: &Place) -> bool {
	owner.local == place.local
		&& (owner.path.iter().zip(&place.path)).all(|(a, b)| {
			matches!(
				(a, b),
				(PathStep::Index(_), PathStep::Index(_))
					| (PathStep::Byte(_), PathStep::Byte(_))
					| (PathStep::View(_), PathStep::View(_))
			) || a == b
		})
}

impl Validator<'_, '_> {
	pub(super) fn select(&mut self, source: Option<&crate::Selected>, target: Option<&Type>) {
		let Some(Type::Selection(selection)) = target else {
			self.report(Rule::Ownership, "a selection needs a selection destination");
			return;
		};
		let Some(source) = source else {
			if !selection.optional {
				self.report(Rule::Ownership, "a required selection cannot be absent");
			}
			return;
		};
		let owner = self.selection_owner(&source.owner);
		let item = self.borrow_source(&source.place, source.guard.as_ref());
		let base = self.owners.resolve(&source.owner);
		let place = self.owners.resolve(&source.place);
		if owner.is_some_and(|ty| ty != selection.owner)
			|| (source.guard.is_some() && !selection.optional)
			|| item.is_some_and(|ty| {
				ty != selection.item
					&& ty != selection.read_type()
					&& !ty.is_optional_of(&selection.item)
			})
			|| place.path.len() < base.path.len()
			|| !is_below(&base, &place)
		{
			self.report(
				Rule::Ownership,
				"the selected place must belong to its declared owner",
			);
		}
	}

	pub(super) fn resolve_selection(
		&mut self,
		local: LocalId,
		owner: &Place,
		selection: &Operand,
		rebind: bool,
	) {
		let base = self.selection_owner(owner);
		let source = self.operand(selection);
		if let Some(Type::Selection(path)) = &source {
			self.owners.selected.insert(local, path.item.clone());
		}
		let destination = if rebind {
			let Some(binding) = self.local(local) else {
				return;
			};
			if !self.in_scope(local, binding) {
				return;
			}
			if !self.owners.is_reference(local)
				|| self.owners.root(local) != self.owners.root(owner.local)
			{
				self.report(Rule::Ownership, "a new selection must preserve its owner");
			}
			Some(binding.value_type.clone())
		} else {
			self.declare(local, Ownership::Borrowed)
		};
		let selects = |source: &Type, owner: &Type, destination: &Type| {
			let Type::Selection(path) = source else {
				return false;
			};
			path.owner == *owner
				&& (path.read_type() == *destination
					|| (!path.optional && destination.is_optional_of(&path.item)))
		};
		if let (Some(base), Some(source), Some(destination)) = (base, source, destination)
			&& !selects(&source, &base, &destination)
		{
			self.report(
				Rule::Ownership,
				"selection, owner and item have incompatible types",
			);
		}
		let owner = self.owners.resolve(owner).into_owned();
		self.owners.references.insert(local, owner);
		self.flow.assign(local);
	}

	fn selection_owner(&mut self, owner: &Place) -> Option<Type> {
		if self.owners.copies.contains(&self.owners.root(owner.local)) {
			self.report(
				Rule::Ownership,
				"a selection needs the module value of its owner, not a copy",
			);
		}
		self.place(owner, false)
	}

	fn borrow_source(&mut self, place: &Place, guard: Option<&Operand>) -> Option<Type> {
		if let Some(guard) = guard
			&& self.operand(guard).is_some_and(|ty| ty != Type::Boolean)
		{
			self.report(
				Rule::BooleanCondition,
				"a reference guard requires a Boolean",
			);
		}
		let ty = self.place(place, false)?;
		Some(if guard.is_some() && !ty.has_none() {
			Type::union([ty, Type::None])
		} else {
			ty
		})
	}

	pub(super) fn clear_reference(&mut self, local: LocalId) {
		let Some(binding) = self.local(local) else {
			return;
		};
		if self.in_scope(local, binding) {
			if !self.owners.is_reference(local) || !binding.value_type.has_none() {
				self.report(Rule::Ownership, "only an optional reference can be cleared");
			}
			self.flow.assign(local);
		}
	}

	pub(super) fn borrow(&mut self, local: LocalId, place: &Place, guard: Option<&Operand>) {
		let source = self.borrow_source(place, guard);
		let target = self.declare(local, Ownership::Borrowed);
		// An explicit non-optional alias can select a proven payload.
		if let (Some(source), Some(target)) = (source, target)
			&& source != target
			&& (guard.is_some()
				|| !target
					.alternatives()
					.iter()
					.all(|member| source.alternatives().contains(member)))
		{
			self.report(
				Rule::Ownership,
				format!("cannot borrow {source} as {target}"),
			);
		}
		if self.owners.selected.contains_key(&place.local) {
			let storage = if place.path.is_empty() {
				self.owners.selected.get(&place.local).cloned()
			} else {
				place.value_type(self.function).cloned()
			};
			if let Some(storage) = storage {
				self.owners.selected.insert(local, storage);
			}
		}
		let owner = self.owners.resolve(place).into_owned();
		self.owners.references.insert(local, owner);
		self.flow.assign(local);
	}

	/// The owner and projection are fixed. The executable binding contains
	/// the index values, which may change at each reborrow.
	pub(super) fn reborrow(&mut self, local: LocalId, place: &Place, guard: Option<&Operand>) {
		let Some(binding) = self.local(local) else {
			return;
		};
		if !self.in_scope(local, binding) {
			return;
		}
		let Some(source) = self.borrow_source(place, guard) else {
			return;
		};
		if source.has_none() && !binding.value_type.has_none() {
			self.report(
				Rule::Ownership,
				"a reborrow can only add absence to an optional reference",
			);
		}
		let next = self.owners.resolve(place);
		let compatible = self.owners.references.get(&local).is_some_and(|previous| {
			previous.path.len() == next.path.len() && is_below(previous, &next)
		});
		if !compatible {
			self.report(
				Rule::Ownership,
				"reborrow must preserve the owner and projection",
			);
		}
		self.flow.assign(local);
	}

	pub(super) fn expose_owner(&mut self, local: LocalId) {
		if self.owners.is_reference(local) {
			self.report(Rule::Ownership, "cannot expose a local reference");
		}
		self.owners.exposed.insert(local);
	}

	/// Whether a part can move out of the local. A parameter that the function changes gets
	/// another value before the caller sees it.
	fn can_lose(&self, id: LocalId) -> bool {
		let local = self.function.locals.get(id.index());
		local.is_some_and(|local| match local.ownership {
			Ownership::Owned => true,
			Ownership::Mutable => id.index() < self.function.parameter_count,
			_ => false,
		})
	}

	/// The code around the function runs here, and sees what it lent.
	pub(super) fn check_lent(&mut self) {
		if !self.flow.is_reachable() {
			return;
		}
		let parameters = self
			.function
			.locals
			.iter()
			.take(self.function.parameter_count);
		for (parameter, id) in parameters.zip((0..).map(LocalId)) {
			if parameter.ownership == Ownership::Mutable
				&& (!self.flow.assigned(id) || self.flow.missing(&id.into(), false))
			{
				self.report(
					Rule::Ownership,
					format!(
						"{:?} goes back to the caller without a part",
						parameter.name
					),
				);
			}
		}
	}

	fn consume(&mut self, id: LocalId) {
		let Some(local) = self.function.locals.get(id.index()) else {
			return;
		};
		if !self.can_lose(id) || local.is_static || self.owners.exposed.contains(&id) {
			self.report(Rule::Ownership, format!("cannot consume {:?}", local.name));
			return;
		}
		self.flow.consume(id);
		for reference in self.owners.invalidated(&id.into()) {
			self.flow.consume(reference);
		}
	}

	pub(super) fn drop_local(
		&mut self,
		id: LocalId,
		destructor: Option<FunctionId>,
		conditional: bool,
	) {
		let Some(local) = self.local(id) else { return };
		if self.in_scope(id, local) && !conditional && !self.flow.assigned(id) {
			self.report(
				Rule::AssignedBeforeRead,
				format!("{:?} may be unassigned", local.name),
			);
		}
		self.consume(id);
		if let Some(destructor) = destructor {
			self.destructor(&local.value_type, destructor);
		}
	}

	pub(super) fn defer(&mut self, id: LocalId, destructor: FunctionId) {
		let Some(local) = self.local(id) else { return };
		self.in_scope(id, local);
		if local.ownership != Ownership::Owned || !self.owners.deferred.insert(id) {
			self.report(
				Rule::Ownership,
				"a deferred drop needs a distinct owned local",
			);
		}
		self.destructor(&local.value_type, destructor);
	}

	pub(super) fn finalize(
		&mut self,
		place: &Place,
		destructor: FunctionId,
		next: Option<&Step<'_>>,
	) {
		let Some(local) = self.local(place.local) else {
			return;
		};
		if place.path.is_empty() && local.ownership == Ownership::Owned {
			// A replacement preserves aliases of the slot. Its old contents
			// may already have moved, so guard the call with the live flag.
			self.in_scope(place.local, local);
			let ready = matches!(next,
				Some(Step::Statement(Statement::Assign {
					place: destination,
					value: Value::Use(input),
				})) if destination == place && input.place().is_none_or(|source| {
					source.path.is_empty()
					&& source.local != place.local
					&& self.function.locals.get(source.local.index()).is_some_and(|s| s.ownership == Ownership::Owned)
				})
			);
			if !ready || !self.owners.deferred.contains(&place.local) {
				self.report(
					Rule::Ownership,
					"finalizing a local requires deferred cleanup and an immediate replacement",
				);
			}
			self.destructor(&local.value_type, destructor);
			return;
		}
		if let Some(ty) = self.check_place(place, false, true) {
			if place.path.is_empty()
				&& !self.owners.is_reference(place.local)
				&& !self
					.function
					.locals
					.get(place.local.index())
					.is_some_and(|l| l.ownership == Ownership::Mutable)
			{
				self.report(Rule::Ownership, "a finalizer needs a field or an item");
			}
			self.destructor(&ty, destructor);
		}
	}

	pub(super) fn defer_child(&mut self, place: &Place, id: FunctionId) {
		let Some(ty) = self.check_place(place, false, true) else {
			return;
		};
		let parameter = &self.function.locals[0].value_type;
		if place.local != LocalId(0)
			|| place.path.is_empty() && !matches!(parameter, Type::Union(_))
			|| self.function.parameter_count != 1
			|| self.function.locals[0].ownership != Ownership::Borrowed
			|| self.function.errors.is_some()
			|| self.function.result != Type::Void
			|| self.function.is_async
		{
			self.report(
				Rule::Ownership,
				"a deferred child must belong to the destructor parameter",
			);
		}
		// The enclosing test can select an alternative of a union.
		let target = self
			.program
			.functions
			.get(id.index())
			.and_then(|f| f.locals.first())
			.map(|local| &local.value_type)
			.filter(|target| ty.alternatives().contains(target))
			.unwrap_or(&ty);
		self.destructor(target, id);
	}

	pub(super) fn destructor(&mut self, ty: &Type, id: FunctionId) {
		let Some(function) = self.program.functions.get(id.index()) else {
			self.report(Rule::KnownCallee, format!("missing destructor {}", id.0));
			return;
		};
		if function.parameter_count != 1
			|| !function.locals.first().is_some_and(|parameter| {
				parameter.ownership == Ownership::Borrowed && &parameter.value_type == ty
			})
			|| function.result != Type::Void
			|| function.errors.is_some()
			|| function.is_async
		{
			self.report(
				Rule::Ownership,
				format!(
					"{} must borrow one {} and return Void without throwing or waiting",
					function.name, ty
				),
			);
		}
	}

	/// Only record fields can leave an individually assignable hole.
	/// A last use through an index consumes its containing collection.
	fn consume_place(&mut self, source: &Place) {
		if source.path.contains(&PathStep::Contents) {
			self.report(Rule::Ownership, "cannot move a part of a cell");
			return;
		}
		let field = consumed(source);
		if field.path.is_empty() {
			self.consume(source.local);
		} else if !self.can_lose(source.local) || self.owners.exposed.contains(&source.local) {
			self.report(
				Rule::Ownership,
				"cannot move a field of a borrowed or exposed local",
			);
		} else {
			self.flow.take_field(&field);
			for alias in self.owners.invalidated(&field) {
				self.flow.consume(alias);
			}
		}
	}

	/// A storage site takes an independent value.
	pub(super) fn stored(&mut self, operand: &Operand) -> Option<Type> {
		match operand {
			Operand::Move(place) => {
				let value_type = self.place(place, false);
				self.consume_place(place);
				value_type
			}
			Operand::Copy(place) | Operand::Place(place) => self.place(place, false),
			_ => self.operand(operand),
		}
	}

	/// Only a move gives a task or an observer to a place that can hold one, at any depth.
	pub(super) fn check_handle(&mut self, operand: &Operand, target: &Type) {
		let (Operand::Copy(place) | Operand::Place(place)) = operand else {
			return;
		};
		let copies_handle = |source: &Type| {
			(target.shared(source)).any(|(kept, given)| given.holds_handle() && kept.holds_handle())
		};
		if place.value_type(self.function).is_some_and(copies_handle) {
			self.report(
				Rule::Ownership,
				"a task or an observer has a single handle, which moves",
			);
		}
	}

	/// Check the contract independently of the types. A parameter supplied
	/// by a closure can be read on every invocation, so it must borrow.
	pub(super) fn check_contract(
		&mut self,
		arguments: &[Operand],
		parameters: impl Iterator<Item = Ownership>,
	) {
		let mut borrowed: Vec<Place> = Vec::new();
		for (argument, mode) in arguments.iter().zip(parameters) {
			match (mode, argument) {
				(
					Ownership::Owned,
					Operand::Place(_) | Operand::Borrow(_) | Operand::Forward(_),
				) => {
					self.report(
						Rule::Ownership,
						"an owned parameter needs a copy, move or constant",
					);
				}
				(Ownership::Owned, Operand::Gather(_)) => {
					self.report(Rule::Ownership, "a variadic list cannot be taken");
				}
				(mode, Operand::Gather(parts)) => {
					for part in parts {
						if mode == Ownership::Mutable {
							self.write_through(&part.place);
						}
						borrowed.push(self.owners.resolve(&part.place).into_owned());
					}
				}
				(Ownership::Mutable, Operand::Borrow(place)) => {
					self.write_through(place);
					borrowed.push(self.owners.resolve(place).into_owned());
				}
				(Ownership::Mutable, _) => {
					self.report(
						Rule::Ownership,
						"a mutable parameter needs an explicit borrow",
					);
				}
				(Ownership::Borrowed, Operand::Move(_)) => {
					self.report(Rule::Ownership, "cannot move into a borrowed parameter");
				}
				(Ownership::Borrowed, Operand::Place(place))
					if (place.value_type(self.function)).is_some_and(Type::is_immediate) => {}
				(Ownership::Borrowed, Operand::Place(place) | Operand::Borrow(place)) => {
					borrowed.push(self.owners.resolve(place).into_owned());
				}
				(Ownership::Owned, Operand::Move(place)) => {
					let moved = consumed(place);
					let is_lent = borrowed.iter().any(|lent| {
						lent.local == moved.local
							&& (lent.path.starts_with(&moved.path)
								|| moved.path.starts_with(&lent.path))
					});
					if is_lent {
						self.report(
							Rule::Ownership,
							"cannot borrow and move the same owner in a call",
						);
					}
				}
				_ => {}
			}
		}
	}
}

/// What a move leaves without a value: a field, or the whole collection of an item.
fn consumed(source: &Place) -> Place {
	let mut place = source.clone();
	let is_field =
		|step: &PathStep| matches!(step, PathStep::Position(_) | PathStep::Shared { .. });
	if let Some(index) = place.path.iter().position(|step| !is_field(step)) {
		place.path.truncate(index);
	}
	place
}
