//! What a change of a linked collection does to the links.

use fa_parser::SourceSpan;

use super::effects::Owner;
use super::links::Links;
use super::{End, Side};
use crate::access::Changed;
use crate::check::Checker;
use crate::checked::{Field, LocalId, PathStep, Statement, Type};
use crate::codes;
use crate::scopes::Body;
use crate::syntax::{self, Member, View};
use crate::values::{Effects, Value};

/// The links that the elements of a collection have in one relation.
pub(crate) struct Linked {
	links: Links,
	end: End,
}

impl Linked {
	/// The function that ends the links of an element.
	fn removal(&self) -> &'static str {
		match self.end {
			End::Holder => "removeHolder",
			End::Target => "removeTarget",
		}
	}
}

impl<'tree> Checker<'tree> {
	/// The relations of a collection, found from its place.
	pub(crate) fn linked_by(
		&mut self,
		body: &mut Body<'tree>,
		(root, path): (LocalId, &[PathStep]),
		(ty, span): (Type, SourceSpan),
	) -> Option<Vec<Linked>> {
		if !ty.is_pool() {
			return Some(Vec::new());
		}
		let (root, paths) = body.expand_paths(&self.types, root, path);
		let mut linked = Vec::new();
		for path in &paths {
			let Some(owner) = self.owner_at(body, root, path) else {
				continue;
			};
			for side in self.relations_of(&owner, ty) {
				if paths.len() > 1 {
					let message =
						"Several collections can be here: change each one through its owner";
					self.error(codes::LONE_COLLECTION, message, span);
					return None;
				}
				let links = self.links_at(body, &side.relation, (root, path), span)?;
				linked.push(Linked {
					links,
					end: side.end,
				});
			}
		}
		Some(linked)
	}

	/// The owner of the collection at a place.
	fn owner_at(&self, body: &Body, root: LocalId, path: &[PathStep]) -> Option<Owner> {
		match path.last() {
			None => {
				let mut modules = body.modules.iter();
				let (_, id) = modules.find(|(local, _)| *local == root)?;
				Some(Owner::Module(self.globals.name_of(*id)))
			}
			Some(&PathStep::Field(ty @ Type::Object(id), field)) => {
				Some(Owner::Field(ty, self.types.fields(id)[field].name.clone()))
			}
			_ => None,
		}
	}

	/// Ends the links of an element, before it leaves.
	pub(crate) fn end_links(
		&mut self,
		body: &mut Body<'tree>,
		linked: &[Linked],
		slot: &Value,
		statements: &mut Vec<Statement>,
	) -> Option<()> {
		for one in linked {
			let method = one.removal();
			let call =
				self.links_call(body, &one.links, method, vec![slot.clone()], slot.span())?;
			statements.push(call.into_statement().0);
		}
		Some(())
	}

	/// Ends the links of every element.
	pub(crate) fn end_all_links(
		&mut self,
		body: &mut Body<'tree>,
		place: (LocalId, &[PathStep]),
		(ty, span): (Type, SourceSpan),
		statements: &mut Vec<Statement>,
	) -> Option<()> {
		for one in self.linked_by(body, place, (ty, span))? {
			let call = self.links_call(body, &one.links, "clear", Vec::new(), span)?;
			statements.push(call.into_statement().0);
		}
		Some(())
	}

	/// The sides that the literal given to `add` sets. They are linked once the element has a slot.
	pub(crate) fn given_sides(
		&mut self,
		item: Type,
		argument: usize,
	) -> Option<Vec<(Side, usize)>> {
		let members = match syntax::view(self.tree, syntax::ungrouped(self.tree, argument)) {
			View::Object(members) | View::TypedObject { members, .. } => members,
			_ => return Some(Vec::new()),
		};
		let mut given = Vec::new();
		for &member in members {
			let Member::Field {
				name,
				value: Some(value),
				..
			} = syntax::member(self.tree, member)
			else {
				continue;
			};
			let text = self.text(name);
			if let Some(side) = self.side_named(item, text) {
				let Type::Object(object) = item else {
					unreachable!("a type with sides")
				};
				self.require_access(self.types.object_owner(object), text, name.span())?;
				if given
					.iter()
					.any(|(other, _): &(Side, _)| other.name == side.name)
				{
					let message = format!("`{text}` is given twice: remove one of them");
					self.error(codes::FIELD_GIVEN_TWICE, message, name.span());
					return None;
				}
				self.writable_side(&side, name.span())?;
				given.push((side, value));
				self.relations.given.insert(member);
			}
		}
		Some(given)
	}

	/// Finds the elements that a literal gives, before the new one is there.
	pub(crate) fn given_targets(
		&mut self,
		body: &mut Body<'tree>,
		(pool, place): (&Value, (LocalId, &[PathStep])),
		given: Vec<(Side, usize)>,
		statements: &mut Vec<Statement>,
	) -> Option<(Vec<(Links, Value)>, Effects)> {
		let mut found = Vec::new();
		let mut effects = Effects::NONE;
		let (root, paths) = body.expand_paths(&self.types, place.0, place.1);
		for (side, value) in given {
			let relation = &side.relation;
			let [path] = paths.as_slice() else {
				let message = "Several collections can be here: change each one through its owner";
				self.error(codes::LONE_COLLECTION, message, pool.span());
				return None;
			};
			let owner = self.owner_at(body, root, path);
			if !owner.is_some_and(|owner| self.is_end(&owner, &side)) {
				let message = format!(
					"Only an element of `{}` can have a `{}`",
					self.text(relation.holders.name),
					self.text(side.name)
				);
				self.error(codes::COPY_LINK, message, pool.span());
				return None;
			}
			let links = self.links_at(body, relation, (root, path), pool.span())?;
			let targets = match syntax::view(self.tree, value) {
				View::List(items) if side.shape.is_many() => items.to_vec(),
				_ if side.shape.is_many() => {
					let message = "Write the elements to link between brackets, as in `[ana, bao]`";
					self.error(codes::NOT_MUTABLE, message, self.span(value));
					return None;
				}
				_ => vec![value],
			};
			for target in targets {
				let target =
					self.target_slot(body, &links, relation.targets, target, statements)?;
				effects = effects.then(target.effects);
				if !effects.completes {
					return Some((found, effects));
				}
				found.push((links.clone(), target));
			}
		}
		Some((found, effects))
	}

	/// Links a new element to what its literal gives.
	pub(crate) fn link_given(
		&mut self,
		body: &mut Body<'tree>,
		slot: &Value,
		targets: Vec<(Links, Value)>,
		statements: &mut Vec<Statement>,
	) -> Option<()> {
		for (links, target) in targets {
			let span = target.span();
			let call = self.links_call(body, &links, "link", vec![slot.clone(), target], span)?;
			statements.push(call.into_statement().0);
		}
		Some(())
	}

	/// A function that removes elements ends their links, so it must see them.
	pub(crate) fn links_follow(
		&mut self,
		body: &mut Body<'tree>,
		changed: &[Changed],
		span: SourceSpan,
	) -> Option<()> {
		if !self.has_relations() {
			return Some(());
		}
		for one in changed {
			for place in &one.places {
				let (pool, path) = match (one.collection, place.split_last()) {
					(Some(pool), _) => (pool, place.as_slice()),
					(None, Some((&PathStep::Index(pool, _), path))) => (pool, path),
					_ => continue,
				};
				self.pool_links_follow(body, changed, (one.root, path, pool), span)?;
			}
		}
		Some(())
	}

	fn pool_links_follow(
		&mut self,
		body: &mut Body<'tree>,
		changed: &[Changed],
		(root, path, pool): (LocalId, &[PathStep], Type),
		span: SourceSpan,
	) -> Option<()> {
		let Some(owner) = self.owner_at(body, root, path).filter(|_| pool.is_pool()) else {
			return Some(());
		};
		for side in self.relations_of(&owner, pool) {
			let (root, links) = match path.split_last() {
				None => {
					let links = self.module_links(&side.relation)?;
					(self.module_local(body, links)?, Vec::new())
				}
				Some((step, before)) => {
					let &PathStep::Field(ty @ Type::Object(id), _) = step else {
						unreachable!("the collection of an owner")
					};
					let (links, _) = Field::find(self.types.fields(id), &side.relation.links)?;
					let links = PathStep::Field(ty, links);
					(root, before.iter().cloned().chain([links]).collect())
				}
			};
			let follows = |one: &Changed| {
				one.root == root && one.places.iter().any(|place| starts(&links, place))
			};
			if !changed.iter().any(follows) {
				let message = format!(
					"The elements of `{}` have links, which the function doesn't see: give it the value that has this collection, or change the collection here",
					self.text(side.relation.collection(side.end).name)
				);
				self.error(codes::LONE_COLLECTION, message, span);
				return None;
			}
		}
		Some(())
	}
}

/// Whether a path goes through a place, whatever the elements on the way.
fn starts(path: &[PathStep], place: &[PathStep]) -> bool {
	place.len() <= path.len()
		&& path.iter().zip(place).all(|steps| match steps {
			(PathStep::Field(_, one), PathStep::Field(_, other)) => one == other,
			(PathStep::Index(..), PathStep::Index(..)) => true,
			_ => false,
		})
}
