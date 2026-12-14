//! Ownership of the data a value stores, rather than all types it mentions.
//!
//! `documentation/advanced/memory-management.md` defines these categories.
//! Queries follow owned fields and selected union payloads. References,
//! synchronization handles, function signatures and phantom arguments do not
//! make their containing value own their targets.

use std::collections::VecDeque;

use rustc_hash::{FxHashMap, FxHashSet};

use super::global::is_local;
use super::{CollKind, FieldFlags, SyncKind, TypeId, TypeKind, TypeStore};
use crate::ids::{NominalId, ParamId, Sym};

/// A step from an owner to one of its owned parts ([`TypeStore::unique_path`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OwnedStep {
	Field(Sym),
	/// A position of a tuple.
	Position(usize),
	/// An item (or a key) of a collection.
	Item,
	/// The alternative of a union that owns the value (not the value of an
	/// optional, which has one).
	Alternative(TypeId),
	/// The member of a named union that owns the value.
	Member(NominalId, u16),
}

/// The storage rule of a type. Unique ownership takes precedence over structure
/// ownership; neither is inferred from the implementation's copy/drop flags.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ownership {
	/// Bounded value data, including String and non-owning references/addresses.
	Ordinary,
	/// A collection, an owned recursive graph, or an owner of either.
	Structure,
	/// A Task, a destroy resource, a built-in lifetime owner, or an owner of one.
	Unique,
	/// Mutex, Channel or an atomic: copying the handle retains its identity.
	SharedHandle,
	/// An owned type parameter must be substituted before choosing a category.
	Dependent,
	/// Error recovery or an unfinished declaration: no ownership error is proven.
	Unresolved,
}

impl TypeStore {
	/// The canonical category of the value's owned data. Phantom arguments,
	/// references and callable signatures do not own the types they mention.
	/// The type is walked at each query: no answer is cached.
	pub fn ownership(&self, ty: TypeId) -> Ownership {
		let walk = self.owned_graph(ty);
		walk.decided.unwrap_or_else(|| walk.category())
	}

	/// The type parameters whose values a value of `ty` owns, those that
	/// make it `Dependent`: copying the value copies a value of each. None
	/// through a function signature, a reference or a shared handle, nor in
	/// a value that is unique or a shared handle by itself.
	pub fn owned_params(&self, ty: TypeId) -> Vec<ParamId> {
		let walk = self.owned_graph(ty);
		if walk.decided.is_some() {
			return Vec::new();
		}
		walk.params
	}

	fn owned_graph(&self, ty: TypeId) -> OwnedGraph {
		let mut walk = OwnedGraph::default();
		walk.push(ty, true);
		while let Some(visit) = walk.pending.pop() {
			if visit.leaving {
				walk.active.remove(&visit.ty);
			} else if let Some(category) = walk.visit(self, visit.ty, visit.alias) {
				walk.decided = Some(category);
				break;
			}
		}
		walk
	}

	/// Whether the payloads the store gives for `nominal` are known to be
	/// complete and current. Not for a generic union other than its own
	/// declaration: the store builds an instance's list once, from the
	/// declaration's data at that time (none yet, or those of an earlier
	/// revision of the source), and a type can be published before the
	/// registration of its declaration. Not for a list this view set for a
	/// global nominal: it may be a placeholder for, or hide, the published
	/// one. The query answers `Unresolved` rather than read them
	/// (`design/tasks/Refresh generic union payloads after declaration changes.md`).
	fn has_current_payloads(&self, nominal: NominalId) -> bool {
		let info = self.nominal(nominal);
		let declaration = self.list_items(info.args).is_empty()
			|| self
				.generic_nominal(info.key)
				.is_some_and(|(generic, _)| generic == nominal);
		self.has_payloads(nominal)
			&& declaration
			&& !(!is_local(nominal.0) && self.payloads.contains_key(&nominal))
	}

	/// A unique value by itself, whatever it holds: a Task, a resource (a type
	/// declaring `destroy`) or a built-in lifetime owner.
	pub fn is_unique_boundary(&self, ty: TypeId) -> bool {
		match self.kind(ty) {
			TypeKind::Task(..) | TypeKind::Subscription => true,
			TypeKind::Object(_) => self.is_resource(ty),
			TypeKind::Sync(kind, _) => matches!(
				kind,
				SyncKind::Guard
					| SyncKind::Worker
					| SyncKind::WorkerPool
					| SyncKind::TcpListener
					| SyncKind::TcpStream
			),
			_ => false,
		}
	}

	/// The shortest path of owned data from a unique `ty` to its unique
	/// boundary, and that boundary, for diagnostics. Unions, optionals,
	/// members and recursive references are crossed without a step.
	pub fn unique_path(&self, ty: TypeId) -> Option<(Vec<OwnedStep>, TypeId)> {
		let mut parents: FxHashMap<TypeId, Option<(TypeId, Option<OwnedStep>)>> =
			FxHashMap::default();
		parents.insert(ty, None);
		let mut queue = VecDeque::from([ty]);
		while let Some(current) = queue.pop_front() {
			if self.is_unique_boundary(current) {
				let mut path = Vec::new();
				let mut at = current;
				while let Some(Some((parent, step))) = parents.get(&at) {
					path.extend(*step);
					at = *parent;
				}
				path.reverse();
				return Some((path, current));
			}
			for (part, step) in self.owned_parts(current) {
				if !parents.contains_key(&part) && self.is_unique(part) {
					parents.insert(part, Some((current, step)));
					queue.push_back(part);
				}
			}
		}
		None
	}

	/// The owned parts of a composite, with the step that reaches each.
	fn owned_parts(&self, ty: TypeId) -> Vec<(TypeId, Option<OwnedStep>)> {
		match self.kind(ty) {
			TypeKind::Object(shape) => self
				.shape_fields(shape)
				.iter()
				.filter(|field| {
					!field
						.flags
						.intersects(FieldFlags::RELATION | FieldFlags::METHOD)
				})
				.map(|field| (field.ty, Some(OwnedStep::Field(field.name))))
				.collect(),
			TypeKind::Collection(_, item, key) => {
				vec![(item, Some(OwnedStep::Item)), (key, Some(OwnedStep::Item))]
			}
			TypeKind::CArray(item, _) => vec![(item, Some(OwnedStep::Item))],
			TypeKind::Tuple(list) => self
				.list_items(list)
				.iter()
				.enumerate()
				.map(|(position, &item)| (item, Some(OwnedStep::Position(position))))
				.collect(),
			TypeKind::Union(list) => {
				let items = self.list_items(list);
				let optional = items.iter().filter(|&&item| item != TypeId::NONE).count() == 1;
				items
					.iter()
					.map(|&item| (item, (!optional).then_some(OwnedStep::Alternative(item))))
					.collect()
			}
			TypeKind::NamedUnion(nominal, mask) => {
				let count = self.sym_list(self.nominal(nominal).members).len() as u16;
				(0..count)
					.filter(|&index| self.mask_has(mask, index))
					.map(|index| {
						let step = OwnedStep::Member(nominal, index);
						(self.payload(nominal, index), Some(step))
					})
					.collect()
			}
			TypeKind::Member(nominal, index) => vec![(self.payload(nominal, index), None)],
			TypeKind::Rec(_) => self
				.rec_target(ty)
				.map(|target| (target, None))
				.into_iter()
				.collect(),
			_ => Vec::new(),
		}
		.into_iter()
		.filter(|(part, _)| !part.is_unset())
		.collect()
	}

	pub fn is_structure(&self, ty: TypeId) -> bool {
		self.ownership(ty) == Ownership::Structure
	}

	pub fn is_unique(&self, ty: TypeId) -> bool {
		self.ownership(ty) == Ownership::Unique
	}
}

/// A type to visit, or to leave once its children are visited. `alias`: the
/// queried type itself, or what it stands for (a recursive target, a
/// member's payload), whose shared handle is the answer rather than a part.
#[derive(Clone, Copy)]
struct Visit {
	ty: TypeId,
	leaving: bool,
	alias: bool,
}

/// Iterative DFS: sharing a child is not recursion, and an ownership boundary
/// stops a cycle. Each owned type and edge is visited once, without a depth cap.
#[derive(Default)]
struct OwnedGraph {
	pending: Vec<Visit>,
	visited: FxHashSet<TypeId>,
	active: FxHashSet<TypeId>,
	structure: bool,
	dependent: bool,
	unresolved: bool,
	/// The type parameters met (`TypeStore::owned_params`).
	params: Vec<ParamId>,
	/// The category a part decided alone.
	decided: Option<Ownership>,
}

impl OwnedGraph {
	fn push(&mut self, ty: TypeId, alias: bool) {
		self.pending.push(Visit {
			ty,
			leaving: false,
			alias,
		});
	}

	/// The category of what was visited, once no part decided it alone.
	fn category(&self) -> Ownership {
		if self.unresolved {
			Ownership::Unresolved
		} else if self.dependent {
			Ownership::Dependent
		} else if self.structure {
			Ownership::Structure
		} else {
			Ownership::Ordinary
		}
	}

	/// Records what `ty` owns, or returns the answer it decides alone.
	fn visit(&mut self, types: &TypeStore, ty: TypeId, alias: bool) -> Option<Ownership> {
		if ty.is_unset() {
			self.unresolved = true;
			return None;
		}
		if types.is_unique_boundary(ty) {
			return Some(Ownership::Unique);
		}
		match types.kind(ty) {
			TypeKind::Sync(
				SyncKind::AtomicInteger
				| SyncKind::AtomicBoolean
				| SyncKind::Mutex
				| SyncKind::Channel,
				_,
			) if alias => return Some(Ownership::SharedHandle),
			TypeKind::Param(param) if !types.param(param).value => {
				self.dependent = true;
				if !self.params.contains(&param) {
					self.params.push(param);
				}
			}
			TypeKind::ImplicitParam(..) => self.dependent = true,
			TypeKind::Unknown => self.unresolved = true,
			// The open `Error` type is conservatively a structure. A concrete
			// error member is not this case: it follows its actual payload,
			// unique data included: `MEM005` refuses it at the declaration.
			TypeKind::ErrorTop | TypeKind::Bytes => self.structure = true,
			TypeKind::Object(_)
			| TypeKind::Collection(..)
			| TypeKind::CArray(..)
			| TypeKind::Tuple(_)
			| TypeKind::Union(_)
			| TypeKind::NamedUnion(..)
			| TypeKind::Member(..)
			| TypeKind::Rec(_) => self.enter(types, ty, alias),
			TypeKind::Never
			| TypeKind::Void
			| TypeKind::None
			| TypeKind::Boolean
			| TypeKind::BoolLit(_)
			| TypeKind::Int(_)
			| TypeKind::SymInt(_)
			| TypeKind::Float(_)
			| TypeKind::FloatLit(..)
			| TypeKind::BigInt
			| TypeKind::BigIntLit(_)
			| TypeKind::Percentage
			| TypeKind::String
			| TypeKind::StringLit(_)
			| TypeKind::Enum(..)
			| TypeKind::EnumMember(..)
			| TypeKind::Fields(_)
			| TypeKind::CStruct(_)
			| TypeKind::Pointer(_)
			| TypeKind::CString
			| TypeKind::Function(_)
			| TypeKind::Iterator(..)
			| TypeKind::Ref(..)
			| TypeKind::Range
			| TypeKind::Const(_)
			| TypeKind::Param(_)
			| TypeKind::Task(..)
			| TypeKind::Subscription
			| TypeKind::Sync(..) => {}
		}
		None
	}

	/// Visits the owned children of a composite once; meeting it again while
	/// its children are visited is a cycle of owned data: a structure.
	fn enter(&mut self, types: &TypeStore, ty: TypeId, alias: bool) {
		if self.active.contains(&ty) {
			self.structure = true;
			return;
		}
		if !self.visited.insert(ty) {
			return;
		}
		self.active.insert(ty);
		self.pending.push(Visit {
			ty,
			leaving: true,
			alias,
		});
		match types.kind(ty) {
			TypeKind::Object(shape) => {
				for field in types.shape_fields(shape) {
					if !field
						.flags
						.intersects(FieldFlags::RELATION | FieldFlags::METHOD)
					{
						self.push(field.ty, false);
					}
				}
			}
			TypeKind::Collection(CollKind::InlineArray, item, _) | TypeKind::CArray(item, _) => {
				self.push(item, false)
			}
			TypeKind::Collection(_, item, key) => {
				self.structure = true;
				self.push(item, false);
				self.push(key, false);
			}
			TypeKind::Tuple(list) | TypeKind::Union(list) => {
				for &item in types.list_items(list) {
					self.push(item, false);
				}
			}
			TypeKind::NamedUnion(nominal, mask) => {
				if !types.has_current_payloads(nominal) {
					self.unresolved = true;
					return;
				}
				let count = types.sym_list(types.nominal(nominal).members).len() as u16;
				for index in 0..count {
					if types.mask_has(mask, index) {
						self.payload(types, nominal, index, false);
					}
				}
			}
			TypeKind::Member(nominal, index) => self.payload(types, nominal, index, alias),
			TypeKind::Rec(_) => match types.rec_target(ty) {
				Some(target) => self.push(target, alias),
				None => self.unresolved = true,
			},
			_ => unreachable!("`visit` enters only composite types"),
		}
	}

	fn payload(&mut self, types: &TypeStore, nominal: NominalId, index: u16, alias: bool) {
		// an untrusted list is not read at all: nothing seen in it decides
		if !types.has_current_payloads(nominal) {
			self.unresolved = true;
			return;
		}
		let payload = types.payload(nominal, index);
		if !payload.is_unset() {
			self.push(payload, alias);
		}
	}
}

#[cfg(test)]
mod tests;
