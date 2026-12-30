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
use crate::checked::{Field, FieldDefault, FieldMode, Type};
use crate::codes;
use crate::names::Home;
use crate::syntax::{self, Member, RelationSide, SideKind, View};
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
	/// Whether the field is a pool.
	pub is_many: bool,
	pub relation: Rc<Relation>,
}

pub(crate) struct Relation {
	pub kind: Kind,
	/// The declaration of the type that owns both collections, or `None` for a module.
	pub owner: Option<usize>,
	pub direct: Name,
	/// The reverse side, which names the relation.
	pub reverse: Name,
	/// The name of the hidden field of the owner.
	pub links: String,
	pub holders: Collection,
	pub targets: Collection,
}

impl Relation {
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

/// The name of the hidden field. No program can write it.
fn links_name(holders: &str, field: &str) -> String {
	match field.strip_prefix('#') {
		Some(private) => format!("#{holders}#{private}#private"),
		None => format!("#{holders}#{field}"),
	}
}

/// Whether a field holds links, and not a value that the program writes.
pub(crate) fn is_links_name(name: &str) -> bool {
	name.rfind('#').is_some_and(|separator| separator > 0)
}

impl<'tree> Checker<'tree> {
	/// The fields that hold the links between the collections of a type.
	pub(crate) fn links_fields(&mut self, members: &[usize]) -> Option<Vec<Field>> {
		let mut links = Vec::new();
		for (name, side) in self.written_sides(members) {
			let is_own = self
				.member_named(members, self.collection_name(&side))
				.is_some();
			if is_own && !side.is_many {
				links.push((links_name(self.text(name), "target"), Kind::OwnerField));
			}
		}
		self.nested_links(members, members, &mut links);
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

	/// The relations between the collections of a type, which the types inside it declare.
	fn nested_links(&self, owner: &[usize], members: &[usize], links: &mut Vec<(String, Kind)>) {
		for &member in members {
			let View::TypeDeclaration { value, .. } = syntax::view(self.tree, member) else {
				continue;
			};
			let View::Object(inner) = syntax::view(self.tree, value) else {
				continue;
			};
			for (own, side) in self.written_sides(inner) {
				let holders = self.collection_name(&side);
				if let SideKind::Reverse { field, is_inside } = side.kind
					&& self.member_named(owner, holders).is_some()
					&& self.member_named(inner, holders).is_none()
				{
					let kind = match (side.is_many, is_inside) {
						(_, true) => Kind::ManyToMany,
						(true, _) => Kind::OneToMany,
						_ if self.text(field) == self.text(own) => Kind::Symmetric,
						_ => Kind::OneToOne,
					};
					let holders = self.text(holders.expect("a named collection"));
					links.push((links_name(holders, self.text(field)), kind));
				}
			}
			self.nested_links(owner, inner, links);
		}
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

	fn written_sides(&self, members: &[usize]) -> Vec<(Name, RelationSide)> {
		let sides = members
			.iter()
			.filter_map(|&member| self.written_side(member));
		sides.collect()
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
		for (name, written) in self.sides_of(position) {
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

	fn declaration_of(&self, ty: Type) -> Option<usize> {
		match ty {
			Type::Object(id) => self.types.object_owner(id),
			_ => None,
		}
	}

	fn sides_of(&self, position: usize) -> Vec<(Name, RelationSide)> {
		match syntax::view(self.tree, self.declared_types[position].value()) {
			View::Object(members) => self.written_sides(members),
			_ => Vec::new(),
		}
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
			is_many: written.is_many,
			relation: Rc::new(relation),
		};
		let (owner, collection) = self.named_collection(position, written)?;
		let target = self.linked_item(owner, collection, written)?;
		if written.is_required {
			let message = "The target of a relation can disappear: write `(…)?`, or a `Pool` for several targets";
			return Err(Some((
				codes::REQUIRED_SIDE,
				message.to_owned(),
				name.span(),
			)));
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
			if written.is_many {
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
		let message = format!(
			"`{0}` has no reverse side: declare one in {1}, for example `{0}Of: {2}`",
			self.text(name),
			self.describe(target),
			match written.is_many {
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
		if self.text(name) == self.text(field) && !written.is_many {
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
		let kind = match (direct.is_many, written.is_many, is_inside) {
			(false, true, false) => Kind::OneToMany,
			(false, false, false) => Kind::OneToOne,
			(true, true, true) => Kind::ManyToMany,
			_ => return refuse(codes::RELATION_SHAPE, SHAPES.to_owned()),
		};
		Ok(relation(kind, targets))
	}

	/// The collection that a side names, and the declaration of the type that owns it.
	fn named_collection(
		&mut self,
		position: usize,
		written: &RelationSide,
	) -> Result<(Option<usize>, Collection), Refusal> {
		let name = self.collection_name(written);
		let mut owner = name.and(Some(position));
		while let (Some(declaration), Some(name)) = (owner, name) {
			let value = self.declared_types[declaration].value();
			if let View::Object(members) = syntax::view(self.tree, value)
				&& self.member_named(members, Some(name)).is_some()
			{
				return Ok((
					owner,
					Collection {
						name,
						is_module_value: false,
					},
				));
			}
			owner = self.declared_types[declaration].parent;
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
		let ty = match owner {
			Some(owner) => match self.resolved(owner, span).ok_or(None)? {
				Type::Object(id) => {
					let text = self.text(collection.name);
					Field::find(self.types.fields(id), text).map(|(_, field)| field.value_type)
				}
				_ => None,
			},
			None => self.stored_type(collection.name),
		};
		match ty.ok_or(None)? {
			Type::Array(id) if id.is_pool() => Ok(self.types.item_type(id)),
			_ if !self.relations.moving.insert(collection.name) => Err(None),
			other => {
				let message = format!(
					"`{}` is {}, whose elements move: a relation needs a `Pool` or a `GrowingPool`",
					self.text(collection.name),
					self.describe(other)
				);
				Err(Some((codes::MOVING_ELEMENTS, message, span)))
			}
		}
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

	/// The type that the members of an object type write for a collection. A side isn't one.
	fn member_named(&self, members: &[usize], name: Option<Name>) -> Option<usize> {
		members
			.iter()
			.find_map(|&member| match syntax::member(self.tree, member) {
				Member::Field {
					name: own,
					type_expression,
					..
				} if self.text(own) == self.text(name?) => {
					type_expression.filter(|&ty| syntax::relation_side(self.tree, ty).is_none())
				}
				_ => None,
			})
	}

	fn links_type(&mut self, kind: Kind) -> Option<Type> {
		let scope = self.modules.relations_scope()?;
		let position = self.names.declared_type(Home::Scope(scope), kind.name())?;
		self.resolved(position, SourceSpan::new(0, 0))
	}
}
