//! The relations between the elements of the pools (design/relations.md). A type names the two sides
//! of a relation in its fields. No element holds them: the links are a value of the library, beside
//! the collection that the reverse side names.

mod changes;
mod effects;
mod elements;
mod links;

use std::rc::Rc;

use fa_parser::{Name, SourceSpan};
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use crate::check::Checker;
use crate::checked::{ArrayStorage, Field, FieldDefault, FieldMode, Type};
use crate::codes;
use crate::names::Home;
use crate::syntax::{self, Member, RelationSide, SideKind, SideShape, View};
use crate::values::Value;

pub(crate) use elements::Elements;
pub(crate) use links::{ManySide, slot_of};

/// The sides of the elements of each type, by its declaration.
#[derive(Default)]
pub(crate) struct Relations {
	sides: HashMap<usize, Rc<[Side]>>,
	/// The links between the collections of a module, by the reverse side.
	links: HashMap<Name, Name>,
	/// The side that an assignment changes, once its element is known.
	pub assigned: Option<Box<(Value, Side)>>,
	/// The collection whose elements a lambda receives.
	pub elements: HashMap<usize, Elements>,
	/// The collections refused because their elements move.
	moving: HashSet<Name>,
	/// The one-way sides that the types inside a type declare.
	one_way: HashMap<usize, Rc<[Side]>>,
	/// The types whose sides are not checked yet.
	declared: Vec<usize>,
	are_declared: bool,
	/// The members of the literals that `add` links after it stores the element.
	pub given: HashSet<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
	OneToMany,
	OneToOne,
	ManyToMany,
	Symmetric,
	/// A side without a reverse side, whose target never disappears.
	OneWay,
	OneWayList,
	OwnerField,
}

impl Kind {
	/// The type of the library that holds the links.
	fn name(self) -> &'static str {
		match self {
			Self::OneToMany => "OneToMany",
			Self::OneToOne => "OneToOne",
			Self::ManyToMany => "ManyToMany",
			Self::Symmetric => "Symmetric",
			Self::OneWay => "OneWay",
			Self::OneWayList => "OneWayList",
			Self::OwnerField => "OwnerField",
		}
	}
}

/// What an element is in a relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
	/// It has the direct side, which names its targets.
	Holder,
	Target,
}

impl End {
	pub fn other(self) -> Self {
		match self {
			Self::Holder => Self::Target,
			Self::Target => Self::Holder,
		}
	}
}

/// A field that is a side of a relation.
#[derive(Clone)]
pub(crate) struct Side {
	pub name: Name,
	pub end: End,
	pub shape: SideShape,
	pub relation: Rc<Relation>,
}

pub(crate) struct Relation {
	pub kind: Kind,
	/// The declaration of the type that owns both collections, or `None` for a module.
	pub owner: Option<usize>,
	pub direct: Name,
	/// The reverse side, which names the relation, or the direct one when there is no other.
	pub reverse: Name,
	/// The name of the hidden field of the owner.
	pub links: String,
	pub holders: Collection,
	pub targets: Collection,
}

impl Relation {
	pub fn is_one_way(&self) -> bool {
		matches!(self.kind, Kind::OneWay | Kind::OneWayList)
	}

	/// The collection of the elements at one end.
	pub fn collection(&self, end: End) -> Collection {
		match end {
			End::Holder => self.holders,
			End::Target => self.targets,
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Collection {
	/// Where the program declares it, or names it for a field.
	pub name: Name,
	pub is_module_value: bool,
}

/// What is wrong with a side, or nothing when another place reports it.
type Refusal = Option<(&'static str, String, SourceSpan)>;

const SHAPES: &str = "The reverse side of `field: (Item in items)?` is `Pool<items->field>` or `(items->field)?`, and the one of `field: Pool<Item in items>` is `Pool<in items->field>`";

/// The name of the hidden field. No program can write it. A relation has the name of the collection
/// of its holders, and a one-way side the name of their type.
fn links_name(holders: &str, field: &str) -> String {
	match field.strip_prefix('#') {
		Some(private) => format!("#{holders}#{private}#private"),
		None => format!("#{holders}#{field}"),
	}
}

fn one_way(shape: SideShape) -> Kind {
	match shape.is_many() {
		true => Kind::OneWayList,
		false => Kind::OneWay,
	}
}

/// Whether a field holds links, and not a value that the program writes.
pub(crate) fn is_links_name(name: &str) -> bool {
	name.rfind('#').is_some_and(|separator| separator > 0)
}

impl<'tree> Checker<'tree> {
	/// The fields that hold the links between the collections of a type. Its sides are only read as
	/// they are written: their types would need this one.
	pub(crate) fn links_fields(&mut self, owner: usize) -> Option<Vec<Field>> {
		let mut links = Vec::new();
		for (name, side) in self.sides_of(owner) {
			if self.owner_of(owner, &side) == Some(owner) && side.shape == SideShape::Optional {
				links.push((links_name(self.text(name), "target"), Kind::OwnerField));
			}
		}
		let inside = self.types_inside(owner);
		for &position in &inside {
			for (name, side) in self.sides_of(position) {
				if self.owner_of(position, &side) == Some(owner) {
					links.extend(self.links_of((owner, &inside), position, name, &side));
				}
			}
		}
		let fields = links.into_iter().map(|(name, kind)| {
			Some(Field {
				name,
				value_type: self.links_type(kind)?,
				mode: FieldMode::Plain,
				required_method: false,
				default: Some(FieldDefault::Empty),
			})
		});
		fields.collect()
	}

	/// The links that a side of a type inside the owner declares.
	fn links_of(
		&self,
		(owner, inside): (usize, &[usize]),
		position: usize,
		name: Name,
		side: &RelationSide,
	) -> Option<(String, Kind)> {
		match side.kind {
			SideKind::Reverse { field, is_inside } => {
				let kind = match (side.shape.is_many(), is_inside) {
					(_, true) => Kind::ManyToMany,
					(true, _) => Kind::OneToMany,
					_ if self.text(field) == self.text(name) => Kind::Symmetric,
					_ => Kind::OneToOne,
				};
				let holders = self.text(self.collection_name(side)?);
				Some((links_name(holders, self.text(field)), kind))
			}
			SideKind::Direct { .. } => {
				let is_reversed = inside.iter().any(|&other| {
					self.sides_of(other).iter().any(|(_, reverse)| {
						matches!(reverse.kind, SideKind::Reverse { field, .. } if self.text(field) == self.text(name))
							&& self.owner_of(other, reverse) == Some(owner)
							&& self.written_item(owner, reverse) == Some(position)
					})
				});
				let holder = self.path_inside(Some(owner), position);
				(!is_reversed).then(|| {
					let name = links_name(&holder, self.text(name));
					(name, one_way(side.shape))
				})
			}
		}
	}

	/// The types declared inside a type, at any depth.
	fn types_inside(&self, owner: usize) -> Vec<usize> {
		let mut found = vec![owner];
		let mut read = 0;
		while let Some(&parent) = found.get(read) {
			read += 1;
			let children = (0..self.declared_types.len())
				.filter(|&position| self.declared_types[position].parent == Some(parent));
			found.extend(children);
		}
		found.split_off(1)
	}

	/// The name of a type for the hidden fields of the type around it: `Road.Lane` gives `Road#Lane`.
	fn path_inside(&self, owner: Option<usize>, position: usize) -> String {
		let declared = &self.declared_types[position];
		let name = self.text(declared.name);
		match declared.parent.filter(|_| declared.parent != owner) {
			Some(parent) => format!("{}#{name}", self.path_inside(owner, parent)),
			None => name.to_owned(),
		}
	}

	fn members_of(&self, position: usize) -> &'tree [usize] {
		match syntax::view(self.tree, self.declared_types[position].value()) {
			View::Object(members) => members,
			_ => &[],
		}
	}

	/// The nearest type around a side that declares its collection.
	fn owner_of(&self, position: usize, side: &RelationSide) -> Option<usize> {
		let name = self.collection_name(side)?;
		let mut owner = Some(position);
		while let Some(position) = owner
			&& self.written_collection(position, name).is_none()
		{
			owner = self.declared_types[position].parent;
		}
		owner
	}

	/// The declaration of the elements of a collection, as the owner writes it.
	fn written_item(&self, owner: usize, side: &RelationSide) -> Option<usize> {
		let written = self.written_collection(owner, self.collection_name(side)?)?;
		let (_, &[item]) = syntax::generic_type(self.tree, written)? else {
			return None;
		};
		let single = [syntax::ungrouped(self.tree, item)];
		let operands = match syntax::view(self.tree, item) {
			View::Access(operands) => operands,
			_ => &single,
		};
		let first = self.declared_type(self.text(syntax::identifier(self.tree, operands[0])?))?;
		let (position, length) = self.nested_path(first, operands, 1, false);
		(length == operands.len()).then_some(position)
	}

	/// Whether a member of a type is a side of a relation, which no value holds.
	pub(crate) fn is_side(&self, member: usize) -> bool {
		self.written_side(member).is_some()
	}

	fn written_side(&self, member: usize) -> Option<(Name, RelationSide)> {
		match syntax::member(self.tree, member) {
			Member::Field {
				name,
				type_expression: Some(ty),
				..
			} => Some((name, syntax::relation_side(self.tree, ty)?)),
			_ => None,
		}
	}

	/// The sides that the elements of a type have. The first request checks them.
	pub(crate) fn sides(&mut self, ty: Type) -> Rc<[Side]> {
		let Some(position) = self.declaration_of(ty) else {
			return Rc::default();
		};
		if let Some(known) = self.relations.sides.get(&position) {
			return known.clone();
		}
		self.relations.sides.insert(position, Rc::default());
		let mut sides = Vec::new();
		let mut written_sides = self.sides_of(position);
		if self.is_specialization(position)
			&& let Some((side, _)) = (written_sides.iter())
				.find(|(_, side)| self.owner_of(position, side) != Some(position))
		{
			let message = format!(
				"A type with parameters has no relations: declare the parameters of `{}` on the type around it",
				self.text(self.declared_types[position].name)
			);
			self.error(codes::RELATION_SHAPE, message, side.span());
			written_sides.clear();
		}
		for (name, written) in written_sides {
			match self.side(position, ty, name, &written) {
				Ok(side) => sides.extend(side),
				Err(Some((code, message, span))) => self.error(code, message, span),
				Err(None) => {}
			}
		}
		let sides: Rc<[Side]> = sides.into();
		self.relations.sides.insert(position, sides.clone());
		sides
	}

	/// Whether a type of the program has a side.
	pub(crate) fn has_relations(&self) -> bool {
		self.relations.are_declared
	}

	/// Remembers a type to check once the collections that it names have theirs.
	pub(crate) fn declares_sides(&mut self, position: usize) {
		self.relations.are_declared = true;
		self.relations.declared.push(position);
	}

	pub(crate) fn check_sides(&mut self) {
		while let Some(position) = self.relations.declared.pop() {
			if let Some(ty) = self.declared_types[position].known() {
				self.sides(ty);
			}
		}
	}

	pub(super) fn declaration_of(&self, ty: Type) -> Option<usize> {
		match ty {
			Type::Object(id) => self.types.object_owner(id),
			_ => None,
		}
	}

	fn sides_of(&self, position: usize) -> Vec<(Name, RelationSide)> {
		let members = self.members_of(position).iter();
		(members.filter_map(|&member| self.written_side(member))).collect()
	}

	/// The side `name` of a type, or nothing when its reverse side reports what is wrong.
	fn side(
		&mut self,
		position: usize,
		ty: Type,
		name: Name,
		written: &RelationSide,
	) -> Result<Option<Side>, Refusal> {
		let side = |end, relation| Side {
			name,
			end,
			shape: written.shape,
			relation: Rc::new(relation),
		};
		let (owner, collection) = self.named_collection(position, written)?;
		let target = self.linked_item(owner, collection, written)?;
		if written.shape == SideShape::Required {
			let many = match self.only_grows(owner, collection) {
				true => "an `Array`",
				false => "a `Pool`",
			};
			let message = format!(
				"An element can have no target, for example when it is copied: write `(…)?`, or {many} for several targets"
			);
			return Err(Some((codes::REQUIRED_SIDE, message, name.span())));
		}
		let SideKind::Direct { item } = written.kind else {
			let relation = self.relation(position, ty, name, written)?;
			let end = match relation.kind {
				Kind::Symmetric => End::Holder,
				_ => End::Target,
			};
			return Ok(Some(side(end, relation)));
		};
		if self.type_in(position, item) != Some(target) {
			let message = format!(
				"`{}` holds {}: name this type before `in`",
				self.text(collection.name),
				self.describe(target)
			);
			return Err(Some((codes::RELATION_SHAPE, message, self.span(item))));
		}
		if owner == Some(position) {
			if written.shape.is_many() {
				let message = "A field that points into a collection of its own type has one target: write `(…)?`";
				let refusal = (codes::RELATION_SHAPE, message.to_owned(), name.span());
				return Err(Some(refusal));
			}
			return Ok(Some(side(
				End::Holder,
				Relation {
					kind: Kind::OwnerField,
					owner,
					direct: name,
					reverse: name,
					links: links_name(self.text(name), "target"),
					holders: collection,
					targets: collection,
				},
			)));
		}
		let other = self.declaration_of(target);
		let mut found = None;
		for (reverse, written) in other.map_or_else(Vec::new, |other| self.sides_of(other)) {
			let names_field = |field| self.text(field) == self.text(name);
			if !matches!(written.kind, SideKind::Reverse { field, .. } if names_field(field)) {
				continue;
			}
			// Its own type reports what is wrong with it.
			let Ok(relation) = self.relation(other.ok_or(None)?, target, reverse, &written) else {
				continue;
			};
			if self.linked_item(relation.owner, relation.holders, &written) != Ok(ty) {
				continue;
			}
			if found.replace(side(End::Holder, relation)).is_some() {
				let message = format!("`{}` has another reverse side", self.text(name));
				return Err(Some((codes::SECOND_REVERSE, message, reverse.span())));
			}
		}
		if found.is_some() || other.is_some_and(|other| self.names_reverse(other, name, ty)) {
			return Ok(found);
		}
		if self.only_grows(owner, collection) && written.shape != SideShape::Pool {
			let relation = self.one_way(position, ty, name, (owner, collection), written)?;
			return Ok(Some(side(End::Holder, relation)));
		}
		let other_way = match self.only_grows(owner, collection) {
			true => "write an `Array` instead of the `Pool`".to_owned(),
			false => format!(
				"make `{}` a `Growing{}`, which never removes its elements",
				self.text(collection.name),
				match self.owned_type(owner, collection) {
					Some(Type::Array(id)) => id.storage.name(),
					_ => ArrayStorage::Pool.name(),
				}
			),
		};
		let message = format!(
			"`{0}` has no reverse side: declare one in {1}, for example `{0}Of: {2}`, or {other_way}",
			self.text(name),
			self.describe(target),
			match written.shape.is_many() {
				true => format!("Pool<in …->{}>", self.text(name)),
				false => format!("Pool<…->{}>", self.text(name)),
			}
		);
		Err(Some((codes::NO_REVERSE, message, name.span())))
	}

	/// Whether a reverse side of the other type names this field of `ty`, right or wrong.
	fn names_reverse(&mut self, position: usize, name: Name, ty: Type) -> bool {
		self.sides_of(position).iter().any(|(_, written)| {
			matches!(written.kind, SideKind::Reverse { field, .. } if self.text(field) == self.text(name))
				&& (self.named_collection(position, written))
					.and_then(|(owner, holders)| self.linked_item(owner, holders, written))
					.is_ok_and(|item| item == ty)
		})
	}

	/// Whether a type writes a side that is not right. An error has already said why.
	pub(crate) fn is_wrong_side(&mut self, ty: Type, name: &str) -> bool {
		let written = self
			.declaration_of(ty)
			.map(|position| self.sides_of(position));
		let mut written = written.into_iter().flatten();
		written.any(|(side, _)| self.text(side) == name) && self.side_named(ty, name).is_none()
	}

	/// The relation that a reverse side declares.
	fn relation(
		&mut self,
		position: usize,
		ty: Type,
		name: Name,
		written: &RelationSide,
	) -> Result<Relation, Refusal> {
		let SideKind::Reverse { field, is_inside } = written.kind else {
			return Err(None);
		};
		let (owner, holders) = self.named_collection(position, written)?;
		let holder = self.linked_item(owner, holders, written)?;
		let refuse = |code, message: String| Err(Some((code, message, name.span())));
		let direct = self.declaration_of(holder).and_then(|holder| {
			let mut sides = self.sides_of(holder).into_iter();
			let (name, direct) = sides.find(|(own, _)| self.text(*own) == self.text(field))?;
			Some((holder, name, direct))
		});
		let Some((declaration, direct_name, direct)) = direct else {
			let message = format!(
				"{} has no field `{}` that refers to another element",
				self.describe(holder),
				self.text(field)
			);
			return refuse(codes::UNKNOWN_DIRECT, message);
		};
		let links = links_name(self.text(holders.name), self.text(field));
		let relation = |kind, targets| Relation {
			kind,
			owner,
			direct: direct_name,
			reverse: name,
			links: links.clone(),
			holders,
			targets,
		};
		if self.text(name) == self.text(field) && !written.shape.is_many() {
			if declaration != position {
				let message = "Give the two sides different names: a side with the name of its reverse side links two elements of one type";
				return refuse(codes::RELATION_SHAPE, message.to_owned());
			}
			return Ok(relation(Kind::Symmetric, holders));
		}
		if !matches!(direct.kind, SideKind::Direct { .. }) {
			return refuse(codes::RELATION_SHAPE, SHAPES.to_owned());
		}
		let (target_owner, targets) = self.named_collection(declaration, &direct)?;
		if target_owner != owner || self.linked_item(owner, targets, &direct)? != ty {
			let message = format!(
				"`{}` refers to the elements of `{}`, which are not these",
				self.text(field),
				self.text(targets.name)
			);
			return refuse(codes::RELATION_SHAPE, message);
		}
		let kind = match (direct.shape, written.shape, is_inside) {
			(SideShape::Optional, SideShape::Pool, false) => Kind::OneToMany,
			(SideShape::Optional, SideShape::Optional, false) => Kind::OneToOne,
			(SideShape::Pool, SideShape::Pool, true) => Kind::ManyToMany,
			// The direct side reports it.
			(SideShape::Required, ..) => return Err(None),
			_ => return refuse(codes::RELATION_SHAPE, SHAPES.to_owned()),
		};
		Ok(relation(kind, targets))
	}

	/// Whether the elements of a collection stay there as long as it does.
	fn only_grows(&mut self, owner: Option<usize>, collection: Collection) -> bool {
		let ty = self.owned_type(owner, collection);
		matches!(ty, Some(Type::Array(id)) if id.only_grows())
	}

	/// The relation of a direct side that needs no reverse side.
	fn one_way(
		&mut self,
		position: usize,
		ty: Type,
		name: Name,
		(owner, targets): (Option<usize>, Collection),
		written: &RelationSide,
	) -> Result<Relation, Refusal> {
		let mut holders = Vec::new();
		for &member in owner.map_or(&[] as &[usize], |owner| self.members_of(owner)) {
			let Member::Field { name, .. } = syntax::member(self.tree, member) else {
				continue;
			};
			let collection = Collection {
				name,
				is_module_value: false,
			};
			let held = self.owned_type(owner, collection);
			if held
				.is_some_and(|pool| pool.is_pool() && self.types.collection_item(pool) == Some(ty))
			{
				holders.push(collection);
			}
		}
		if owner.is_none() && self.linked_item(owner, targets, written)? == ty {
			holders.push(targets);
		}
		let &[holders] = holders.as_slice() else {
			let advice = match owner {
				Some(owner) => {
					let owner = self.text(self.declared_types[owner].name);
					format!("exactly one pool of `{owner}` holds {}", self.describe(ty))
				}
				None => "a type owns both collections".to_owned(),
			};
			let message = format!(
				"`{}` needs a reverse side in the elements of `{}`, unless {advice}",
				self.text(name),
				self.text(targets.name),
			);
			return Err(Some((codes::NO_REVERSE, message, name.span())));
		};
		let holder = self.path_inside(owner, position);
		Ok(Relation {
			kind: one_way(written.shape),
			owner,
			direct: name,
			reverse: name,
			links: links_name(&holder, self.text(name)),
			holders,
			targets,
		})
	}

	/// The one-way sides of the elements that a type owns.
	fn one_way_sides(&mut self, owner: usize) -> Rc<[Side]> {
		if let Some(known) = self.relations.one_way.get(&owner) {
			return known.clone();
		}
		let mut sides = Vec::new();
		for position in self.types_inside(owner) {
			let ty = match self.sides_of(position).is_empty() {
				true => None,
				false => self.resolved(position, self.declared_types[position].name.span()),
			};
			let found = ty.map(|ty| self.sides(ty));
			let found = found.iter().flat_map(|sides| sides.iter());
			sides.extend(
				found
					.filter(|side| side.relation.is_one_way() && side.relation.owner == Some(owner))
					.cloned(),
			);
		}
		let sides: Rc<[Side]> = sides.into();
		self.relations.one_way.insert(owner, sides.clone());
		sides
	}

	/// The collection that a side names, and the declaration of the type that owns it.
	fn named_collection(
		&mut self,
		position: usize,
		written: &RelationSide,
	) -> Result<(Option<usize>, Collection), Refusal> {
		let name = self.collection_name(written);
		if let (Some(name), Some(owner)) = (name, self.owner_of(position, written)) {
			let collection = Collection {
				name,
				is_module_value: false,
			};
			return Ok((Some(owner), collection));
		}
		let scope = self.declared_types[position].scope;
		let global = |checker: &mut Self| checker.modules.lookup(checker.text(name?));
		if let Some(name) = self.in_scope(scope, global)
			&& self.is_stored(name)
		{
			return Ok((
				None,
				Collection {
					name,
					is_module_value: true,
				},
			));
		}
		let message = "Name a collection of the type around this one, or of the module".to_owned();
		Err(Some((
			codes::UNDECLARED,
			message,
			self.span(written.collection),
		)))
	}

	/// The type of the elements of a collection that a relation names.
	fn linked_item(
		&mut self,
		owner: Option<usize>,
		collection: Collection,
		written: &RelationSide,
	) -> Result<Type, Refusal> {
		let span = self.span(written.collection);
		match self.owned_type(owner, collection).ok_or(None)? {
			Type::Array(id) if id.is_pool() => Ok(self.types.item_type(id)),
			_ if !self.relations.moving.insert(collection.name) => Err(None),
			other => {
				let message = format!(
					"`{}` is {}, whose elements move: a relation needs a `Pool`, a `Columnar`, a `GrowingPool` or a `GrowingColumnar`",
					self.text(collection.name),
					self.describe(other)
				);
				Err(Some((codes::MOVING_ELEMENTS, message, span)))
			}
		}
	}

	/// The type of a collection of an owner, or of a module.
	fn owned_type(&mut self, owner: Option<usize>, collection: Collection) -> Option<Type> {
		let Some(owner) = owner else {
			return self.stored_type(collection.name);
		};
		let Type::Object(id) = self.resolved(owner, collection.name.span())? else {
			return None;
		};
		let text = self.text(collection.name);
		Field::find(self.types.fields(id), text).map(|(_, field)| field.value_type)
	}

	/// A type written inside a declaration.
	fn type_in(&mut self, position: usize, written: usize) -> Option<Type> {
		self.in_scope(self.declared_types[position].scope, |checker| {
			checker.type_scope = Some(position);
			checker.activate_type(position);
			checker.written_type(written, false)
		})
	}

	fn collection_name(&self, side: &RelationSide) -> Option<Name> {
		syntax::identifier(self.tree, side.collection)
	}

	/// The type that an owner writes for a collection. A side isn't one.
	fn written_collection(&self, owner: usize, name: Name) -> Option<usize> {
		let members = self.members_of(owner).iter();
		members.copied().find_map(|member| {
			let Member::Field {
				name: own,
				type_expression,
				..
			} = syntax::member(self.tree, member)
			else {
				return None;
			};
			type_expression.filter(|&ty| {
				self.text(own) == self.text(name) && syntax::relation_side(self.tree, ty).is_none()
			})
		})
	}

	fn links_type(&mut self, kind: Kind) -> Option<Type> {
		let scope = self.modules.relations_scope()?;
		let position = self.names.declared_type(Home::Scope(scope), kind.name())?;
		self.resolved(position, SourceSpan::new(0, 0))
	}
}
