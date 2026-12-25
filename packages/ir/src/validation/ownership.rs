use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use super::{Rule, Validator};
use crate::{FunctionId, LocalId, Operand, Ownership, PathStep, Place, Type};

/// A borrow of a borrow keeps the original root. Index operands describe
/// the path at binding time. Only that path's shape is needed for writes.
#[derive(Default)]
pub(super) struct Owners {
	references: HashMap<LocalId, Place>,
	exposed: HashSet<LocalId>,
}

impl Owners {
	pub fn is_reference(&self, local: LocalId) -> bool {
		self.references.contains_key(&local)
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
}

impl Validator<'_, '_> {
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
			&& (guard.is_some() || !source.is_optional_of(&target))
		{
			self.report(
				Rule::Ownership,
				format!("cannot borrow {source} as {target}"),
			);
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
			previous.local == next.local
				&& previous.path.len() == next.path.len()
				&& previous.path.iter().zip(&next.path).all(|(a, b)| {
					matches!(
						(a, b),
						(PathStep::Index(_), PathStep::Index(_))
							| (PathStep::Byte(_), PathStep::Byte(_))
					) || a == b
				})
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

	fn consume(&mut self, id: LocalId) {
		let Some(local) = self.function.locals.get(id.index()) else {
			return;
		};
		if local.ownership != Ownership::Owned || self.owners.exposed.contains(&id) {
			self.report(Rule::Ownership, format!("cannot consume {:?}", local.name));
			return;
		}
		self.flow.consume(id);
		for (&reference, place) in &self.owners.references {
			if place.local == id {
				self.flow.consume(reference);
			}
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
		let Some(id) = destructor else { return };
		let Some(function) = self.program.functions.get(id.index()) else {
			self.report(Rule::KnownCallee, format!("missing destructor {}", id.0));
			return;
		};
		if function.parameter_count != 1
			|| !function.locals.first().is_some_and(|parameter| {
				parameter.ownership == Ownership::Borrowed
					&& parameter.value_type == local.value_type
			})
			|| function.result != Type::Void
			|| function.errors.is_some()
		{
			self.report(
				Rule::Ownership,
				format!(
					"{} must borrow one {} and return Void without throwing",
					function.name, local.value_type
				),
			);
		}
	}

	/// A storage site takes an independent value. Moving a field requires
	/// cleanup of its siblings, which is not a whole-local transfer.
	pub(super) fn stored(&mut self, operand: &Operand) -> Option<Type> {
		match operand {
			Operand::Move(place) => {
				let value_type = self.place(place, false);
				if place.path.is_empty() {
					self.consume(place.local);
				} else {
					self.report(Rule::Ownership, "move requires a whole local");
				}
				value_type
			}
			Operand::Copy(place) => self.place(place, false),
			_ => self.operand(operand),
		}
	}

	/// Check the contract independently of the types. A parameter supplied
	/// by a closure can be read on every invocation, so it must borrow.
	pub(super) fn check_contract(
		&mut self,
		arguments: &[Operand],
		parameters: impl Iterator<Item = Ownership>,
	) {
		let mut borrowed = HashSet::new();
		for (argument, mode) in arguments.iter().zip(parameters) {
			match (mode, argument) {
				(Ownership::Owned, Operand::Place(_) | Operand::Borrow(_)) => {
					self.report(
						Rule::Ownership,
						"an owned parameter needs a copy, move or constant",
					);
				}
				(Ownership::Borrowed, Operand::Move(_)) => {
					self.report(Rule::Ownership, "cannot move into a borrowed parameter");
				}
				(Ownership::Borrowed, Operand::Place(place) | Operand::Borrow(place)) => {
					borrowed.insert(self.owners.root(place.local));
				}
				(Ownership::Owned, Operand::Move(place)) if borrowed.contains(&place.local) => {
					self.report(
						Rule::Ownership,
						"cannot borrow and move the same owner in a call",
					);
				}
				_ => {}
			}
		}
	}
}
