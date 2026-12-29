//! A structural view hides fields while retaining the owner's storage.
//! Paths in facts and effects always use positions in the original layout.

use fa_parser::SourceSpan;

use super::{Effect, Step};
use crate::check::Checker;
use crate::checked::{Cleanup, Field, FieldPath, LocalId, PathStep, Type, Types};
use crate::codes;
use crate::scopes::Body;

/// For example, a value with fields `x` and `y` may be seen as `X`, then
/// as `X | Y`. The selected tag comes from `X`, never from hidden fields.
#[derive(Clone, Copy)]
pub(crate) struct StructuralView {
	pub storage: Type,
	pub input: Option<Type>,
}

impl Body<'_> {
	pub(crate) fn view_input(
		&self,
		types: &Types,
		local: LocalId,
		path: &[PathStep],
	) -> Option<Type> {
		let mut input = self.access.views.get(&local)?.input?;
		for step in path {
			input = types.view_step(input, step)?.1;
		}
		Some(input)
	}

	pub(crate) fn storage(&self, types: &Types, local: LocalId, path: &[PathStep]) -> Option<Type> {
		let mut storage = self.access.views.get(&local)?.storage;
		for step in path {
			storage = types.view_step(storage, step)?.1;
		}
		Some(storage)
	}

	pub(crate) fn storage_path(
		&self,
		types: &Types,
		local: LocalId,
		path: &[PathStep],
	) -> FieldPath {
		let mut mapped = path.to_vec();
		if let Some(view) = self.access.views.get(&local) {
			let mut storage = view.storage;
			for step in &mut mapped {
				let Some((actual, next)) = types.view_step(storage, step) else {
					break;
				};
				*step = actual;
				storage = next;
			}
		}
		mapped
	}
}

impl Types {
	/// Whether a reference of this type can hide fields of its place.
	pub(crate) fn has_fields(&self, ty: Type) -> bool {
		self.members(&ty)
			.iter()
			.any(|ty| matches!(ty, Type::Object(_) | Type::Array(_) | Type::Table(_)))
	}

	fn view_step(&self, storage: Type, step: &PathStep) -> Option<(PathStep, Type)> {
		match step {
			PathStep::Field(ty @ Type::Object(view), position) => {
				let name = &self.fields(*view)[*position].name;
				let (object, fields) = self.members(&storage).iter().find_map(|&candidate| {
					if let Type::Object(id) = candidate
						&& self.accepts(*ty, candidate)
					{
						Some((candidate, self.fields(id)))
					} else {
						None
					}
				})?;
				let index = fields.iter().position(|f| f.name == *name)?;
				Some((PathStep::Field(object, index), fields[index].value_type))
			}
			PathStep::Index(sequence, index) => {
				let actual = self
					.members(&storage)
					.iter()
					.copied()
					.find(|ty| self.accepts(*sequence, *ty))?;
				Some((
					PathStep::Index(actual, index.clone()),
					self.collection_item(actual)?,
				))
			}
			PathStep::View(_, bounds) => Some((PathStep::View(storage, bounds.clone()), storage)),
			_ => None,
		}
	}
}

impl Checker<'_> {
	/// Check the choice at the annotation, even if the alias is never read.
	pub(crate) fn check_view_choices(
		&mut self,
		input: Type,
		output: Type,
		span: SourceSpan,
	) -> Option<()> {
		let mut pending = vec![(input, output)];
		let mut visited = std::collections::BTreeSet::new();
		while let Some((source, target)) = pending.pop() {
			if source == target || !visited.insert((source, target)) {
				continue;
			}
			if !self.check_object_choice(target, source, span) {
				return None;
			}
			for &ty in self.types.members(&source) {
				let Some(visible) = self.types.alternative_for(target, ty) else {
					continue;
				};
				if let (Type::Object(from), Type::Object(to)) = (ty, visible) {
					for field in self.types.fields(to) {
						if let Some((_, stored)) = Field::find(self.types.fields(from), &field.name)
						{
							pending.push((stored.value_type, field.value_type));
						}
					}
				} else if let (Some(from), Some(to)) = (
					self.types.collection_item(ty),
					self.types.collection_item(visible),
				) {
					pending.push((from, to));
				}
			}
		}
		Some(())
	}

	pub(super) fn writable_fields(&mut self, path: &[PathStep], span: SourceSpan) -> Option<()> {
		for step in path {
			match step {
				PathStep::Field(ty, index) => {
					self.writable_field(*ty, *index, span)?;
				}
				PathStep::Shared(field) => {
					for choice in &field.choices {
						self.writable_field(Type::Object(choice.object), choice.field, span)?;
					}
				}
				_ => {}
			}
		}
		Some(())
	}

	pub(crate) fn check_view_write(
		&mut self,
		body: &Body,
		local: LocalId,
		path: &[PathStep],
		span: SourceSpan,
	) -> Option<()> {
		let Some(stored) = body.storage(&self.types, local, path) else {
			return Some(());
		};
		self.writable_fields(&body.storage_path(&self.types, local, path), span)?;
		let written = self.place_type(body, local, path).unwrap_or(stored);
		self.writable_type(stored, written, span)
	}

	pub(super) fn check_effect_type(
		&mut self,
		effect: &Effect,
		mut stored: Type,
		span: SourceSpan,
	) -> Option<()> {
		let mut written = effect.declared;
		for step in &effect.path {
			if let (Type::Object(id), Step::Field(name)) = (stored, step) {
				let index = self
					.types
					.fields(id)
					.iter()
					.position(|field| field.name == *name)?;
				// The callee checks access in its own scope. Only a
				// structural substitution can introduce a new restriction.
				if written != stored
					&& !self.same_declaration(
						self.method_owner_for(written),
						self.method_owner_for(stored),
					) {
					self.writable_field(stored, index, span)?;
				}
			}
			if matches!(step, Step::Count | Step::Capacity) {
				break;
			}
			stored = self.step_type(stored, step)?;
			written = self.step_type(written, step)?;
		}
		self.writable_type(stored, written, span)
	}

	fn writable_type(&mut self, stored: Type, written: Type, span: SourceSpan) -> Option<()> {
		if stored == written {
			return Some(());
		}
		let message = if self.types.same_storage(stored, written) {
			if self.types.cleanup_projection(stored, written) == Cleanup::Same
				&& self.types.cleanup_projection(written, stored) == Cleanup::Same
			{
				if let Some((object, index)) = self.types.opened_field(stored, written) {
					self.writable_field(object, index, span)?;
				}
				return Some(());
			}
			"This write would change which destructor runs. Use the same resource type for the changed fields".to_owned()
		} else {
			format!(
				"This write allows {}, but the place stores {}. Use the original type for the changed fields",
				self.describe(written),
				self.describe(stored)
			)
		};
		self.error(codes::NARROWER_WRITE, message, span);
		None
	}
}
