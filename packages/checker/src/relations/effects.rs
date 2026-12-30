//! The declared effects on the sides of a relation. The checker follows the links as a whole, so a
//! path that names a side stands for them.

use fa_parser::{Name, SourceSpan};

use super::{End, Kind, Relation, Side};
use crate::access::{EffectPath, Root, Step};
use crate::check::Checker;
use crate::checked::Type;
use crate::scopes::Body;

/// The value that owns a collection.
pub(super) enum Owner {
	Module(Name),
	/// The type of the value, and the name of its field.
	Field(Type, String),
}

impl<'tree> Checker<'tree> {
	/// The relations of a collection, each with the end that its elements have.
	pub(super) fn relations_of(&mut self, owner: &Owner, collection: Type) -> Vec<Side> {
		let Some(item) = self.types.collection_item(collection) else {
			return Vec::new();
		};
		let mut sides = self.sides(item).to_vec();
		if let Owner::Field(ty, _) = owner {
			let mut others = self.sides(*ty).to_vec();
			others.retain(|side| side.relation.kind == Kind::OwnerField);
			if let Some(owner) = self.declaration_of(*ty) {
				others.extend_from_slice(&self.one_way_sides(owner));
			}
			sides.extend(others.into_iter().map(|side| Side {
				end: End::Target,
				..side
			}));
		}
		sides.retain(|side| self.is_end(owner, side));
		sides
	}

	/// Whether the elements of a collection have this side.
	pub(super) fn is_end(&self, owner: &Owner, side: &Side) -> bool {
		let relation = &side.relation;
		let collection = relation.collection(side.end);
		match owner {
			Owner::Module(name) => relation.owner.is_none() && *name == collection.name,
			Owner::Field(Type::Object(id), name) => {
				relation.owner.is_some()
					&& self.types.object_owner(*id) == relation.owner
					&& name == self.text(collection.name)
			}
			Owner::Field(..) => false,
		}
	}

	/// The path of the links when a path ends with the side of an element.
	pub(crate) fn side_effect(
		&mut self,
		start: &mut Body<'tree>,
		(root, steps): (Root, &[Step]),
		(ty, name): (Type, &str),
		span: SourceSpan,
	) -> Option<EffectPath> {
		let side = self.side_named(ty, name)?;
		// The path still has a meaning after this error.
		let _ = self.writable_side(&side, span);
		let relation = side.relation.clone();
		if relation.kind == Kind::OwnerField {
			let mut steps = steps.to_vec();
			steps.push(Step::Field(relation.links.clone()));
			return Some((root, steps));
		}
		let (root, steps) = match (steps, root) {
			([], Root::Parameter(position)) => {
				self.owner_of_argument(&start.access.interface, position)?
			}
			([steps @ .., Step::Item(_)], root) => (root, steps.to_vec()),
			_ => return None,
		};
		self.links_path(root, &steps, &relation)
	}

	/// The links that change with the elements of a collection.
	pub(crate) fn implied_effects(
		&mut self,
		start: &mut Body<'tree>,
		(root, steps): (Root, &[Step]),
		invalidates: bool,
	) -> Option<Vec<EffectPath>> {
		let (root, steps) = match (steps, root) {
			([], Root::Parameter(position)) if invalidates => {
				self.owner_of_argument(&start.access.interface, position)?
			}
			([steps @ .., Step::Item(_)], root) if invalidates => (root, steps.to_vec()),
			_ if invalidates => return Some(Vec::new()),
			(steps, root) => (root, steps.to_vec()),
		};
		let Some(mut ty) = self.effect_root(start, root) else {
			return Some(Vec::new());
		};
		let mut owner = match root {
			Root::Module(name) => Some(Owner::Module(name)),
			_ => None,
		};
		for step in &steps {
			owner = match step {
				Step::Field(name) => Some(Owner::Field(ty, name.clone())),
				_ => None,
			};
			ty = self.step_type(ty, step)?;
		}
		let Some(owner) = owner.filter(|_| ty.is_pool()) else {
			return Some(Vec::new());
		};
		let sides = self.relations_of(&owner, ty);
		(sides.iter())
			.map(|side| self.links_path(root, &steps, &side.relation))
			.collect()
	}

	/// The path of the links of a relation, from that of one of its collections.
	fn links_path(
		&mut self,
		root: Root,
		steps: &[Step],
		relation: &Relation,
	) -> Option<EffectPath> {
		if relation.owner.is_none() {
			return Some((Root::Module(self.module_links(relation)?), Vec::new()));
		}
		let (_, owner) = steps.split_last()?;
		let mut steps = owner.to_vec();
		steps.push(Step::Field(relation.links.clone()));
		Some((root, steps))
	}
}
