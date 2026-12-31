//! A layout table owns finite type descriptions. A reference in an actual
//! function can reveal one level for a field or array access. Its children
//! point back to the table, never to the expanded parent.
//!
//! A key names the same definition in every table that holds it, so a
//! function keeps its types when it joins another program.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, OnceLock};

use super::{Kind, Type};

/// The definitions in the order of their keys.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layouts(Arc<[(u64, Type)]>);

#[derive(Clone)]
pub struct Recursive(Arc<Edge>);

struct Edge {
	key: u64,
	table: Layouts,
	expanded: OnceLock<Type>,
}

impl PartialEq for Recursive {
	fn eq(&self, other: &Self) -> bool {
		self.key() == other.key()
	}
}
impl Eq for Recursive {}
impl Hash for Recursive {
	fn hash<H: Hasher>(&self, state: &mut H) {
		self.key().hash(state);
	}
}
impl fmt::Debug for Recursive {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "Rec<{}>", self.key())
	}
}

impl Layouts {
	/// The definitions were written before the table existed: only now do their references lead
	/// somewhere, which gives the order of their unions.
	pub fn new(mut definitions: Vec<(u64, Type)>) -> Self {
		definitions.sort_by_key(|&(key, _)| key);
		let known = Self(definitions.clone().into());
		(definitions.iter_mut()).for_each(|(_, definition)| definition.attach(&known));
		Self(definitions.into())
	}

	pub fn definitions(&self) -> impl ExactSizeIterator<Item = &Type> {
		self.0.iter().map(|(_, definition)| definition)
	}

	/// A reference to each definition, in the same order.
	pub fn references(&self) -> impl ExactSizeIterator<Item = Type> {
		self.0.iter().map(|&(key, _)| self.reference(key))
	}

	/// The place of a definition in the table.
	pub fn position(&self, key: u64) -> Option<usize> {
		self.0.binary_search_by_key(&key, |&(key, _)| key).ok()
	}

	pub(super) fn definition(&self, key: u64) -> Option<&Type> {
		Some(&self.0[self.position(key)?].1)
	}

	pub fn reference(&self, key: u64) -> Type {
		Type::Recursive(Recursive(Arc::new(Edge {
			key,
			table: self.clone(),
			expanded: OnceLock::new(),
		})))
	}

	/// All fields of a record must be constructible. A union only needs
	/// one constructible alternative, and an empty collection is finite.
	pub(crate) fn valid(&self) -> bool {
		let finite = |ty: &Type, ready: &[bool]| {
			ty.finite(&|edge| self.position(edge.key()).is_some_and(|index| ready[index]))
		};
		let mut ready = vec![false; self.0.len()];
		loop {
			let mut changed = false;
			for (i, ty) in self.definitions().enumerate() {
				if !matches!(ty, Type::Record(_) | Type::Tagged(_) | Type::Array(..)) {
					return false;
				}
				if !ready[i] && finite(ty, &ready) {
					ready[i] = true;
					changed = true;
				}
			}
			if !changed {
				return ready.iter().all(|&b| b);
			}
		}
	}
}

impl Recursive {
	pub fn key(&self) -> u64 {
		self.0.key
	}

	/// A reference written before its table has no definition yet: [`Type::attach`] orders the
	/// unions again.
	pub(super) fn kind(&self) -> Option<Kind<'_>> {
		match self.0.table.definition(self.key()) {
			Some(ty @ (Type::Record(_) | Type::Tagged(_) | Type::Array(..))) => ty.kind(),
			_ => Some(Kind::Object),
		}
	}

	fn expand(&self) -> &Type {
		self.0.expanded.get_or_init(|| {
			let table = &self.0.table;
			let Some(ty @ (Type::Record(_) | Type::Tagged(_) | Type::Array(..))) =
				table.definition(self.key())
			else {
				return Type::Never;
			};
			let mut ty = ty.clone();
			ty.attach(table);
			ty
		})
	}
}

impl Type {
	/// Whether an alternative is recursive, by itself or as the data of a tagged member.
	pub fn recursive_member(&self) -> bool {
		self.alternatives().iter().any(|ty| match ty {
			Type::Recursive(_) => true,
			Type::Tagged(member) => member.data().is_some_and(Type::recursive_member),
			_ => false,
		})
	}

	pub fn unfold(&self) -> &Type {
		if let Self::Recursive(edge) = self {
			edge.expand()
		} else {
			self
		}
	}

	/// Whether some value of the type is finite, given the references that are.
	fn finite(&self, ready: &impl Fn(&Recursive) -> bool) -> bool {
		match self {
			Self::Recursive(edge) => ready(edge),
			Self::Record(fields) => fields.iter().all(|field| field.value_type.finite(ready)),
			Self::Cell(cell) => cell.contents.value_type.finite(ready),
			Self::Tagged(tag) => tag.data().is_none_or(|data| data.finite(ready)),
			Self::Union(items) => items.iter().any(|item| item.finite(ready)),
			_ => true,
		}
	}

	/// Whether a value of the type can hold a task or an observer, at any depth.
	pub(crate) fn holds_handle(&self) -> bool {
		self.holds_task() || self.holds_observer()
	}

	/// Whether a value of the type can hold a task, at any depth.
	pub fn holds_task(&self) -> bool {
		self.holds(|ty| matches!(ty, Type::Task(_)))
	}

	/// Whether a value of the type can hold an observer, at any depth.
	pub fn holds_observer(&self) -> bool {
		self.holds(|ty| matches!(ty, Type::Observer))
	}

	/// Whether a value of the type can hold a function, at any depth.
	pub fn holds_function(&self) -> bool {
		self.holds(|ty| matches!(ty, Type::Function(_)))
	}

	/// Where the fields of a record or the members of a union are. The copies of the type share them,
	/// so what is known of one is known of the others as long as the program lives.
	pub fn address(&self) -> Option<usize> {
		match self {
			Self::Record(fields) => Some(fields.as_ptr().addr()),
			Self::Union(members) => Some(members.as_ptr().addr()),
			_ => None,
		}
	}

	/// Whether a value of the type can hold a `state` field, at any depth.
	pub fn holds_state(&self) -> bool {
		self.holds(|ty| matches!(ty, Type::Record(fields) if fields.iter().any(|f| f.is_state)))
	}

	/// Whether both types say the same about which fields are `state` fields.
	pub fn has_states_of(&self, other: &Self) -> bool {
		match (self, other) {
			(Self::Record(left), Self::Record(right)) => {
				left.len() == right.len()
					&& left.iter().zip(&**right).all(|(left, right)| {
						left.is_state == right.is_state
							&& left.value_type.has_states_of(&right.value_type)
					})
			}
			(Self::Union(left), Self::Union(right)) => {
				left.len() == right.len()
					&& (left.iter().zip(&**right)).all(|(left, right)| left.has_states_of(right))
			}
			(Self::Tagged(left), Self::Tagged(right)) => match (left.data(), right.data()) {
				(Some(left), Some(right)) => left.has_states_of(right),
				(left, right) => left == right,
			},
			(Self::Array(left, _), Self::Array(right, _))
			| (Self::Set(left), Self::Set(right))
			| (Self::Map(left), Self::Map(right)) => left.has_states_of(right),
			_ => self == other,
		}
	}

	fn holds(&self, is_wanted: fn(&Type) -> bool) -> bool {
		fn holds(ty: &Type, is_wanted: fn(&Type) -> bool, open: &mut Vec<u64>) -> bool {
			let mut inside = |ty: &Type| holds(ty, is_wanted, open);
			match ty {
				_ if is_wanted(ty) => true,
				Type::Record(fields) => fields.iter().any(|field| inside(&field.value_type)),
				Type::Cell(cell) => inside(&cell.contents.value_type),
				Type::Tagged(tag) => tag.data().is_some_and(inside),
				Type::Task(task) => inside(&task.result),
				Type::Union(types) => types.iter().any(inside),
				Type::Array(item, _) | Type::Set(item) | Type::Map(item) => inside(item),
				Type::Recursive(edge) if !open.contains(&edge.key()) => {
					open.push(edge.key());
					holds(edge.expand(), is_wanted, open)
				}
				_ => false,
			}
		}
		holds(self, is_wanted, &mut Vec::new())
	}

	/// Gives their definitions to the references, which were read before the table was complete.
	pub(crate) fn attach(&mut self, layouts: &Layouts) {
		if let Self::Recursive(edge) = self {
			*self = layouts.reference(edge.key());
			return;
		}
		self.each_part(&mut |part| part.attach(layouts));
		if let Self::Union(items) = self {
			Arc::make_mut(items).sort_by(|a, b| a.kind().cmp(&b.kind()));
		}
	}

	/// The key of each reference inside the type.
	pub(super) fn each_layout(&self, visit: &mut impl FnMut(u64)) {
		match self {
			Self::Recursive(edge) => visit(edge.key()),
			Self::Record(fields) => fields.iter().for_each(|f| f.value_type.each_layout(visit)),
			Self::Union(items) => items.iter().for_each(|item| item.each_layout(visit)),
			Self::Tagged(tag) => tag.data().iter().for_each(|data| data.each_layout(visit)),
			Self::Array(item, _) | Self::Set(item) | Self::Map(item) => item.each_layout(visit),
			Self::Cell(cell) => cell.contents.value_type.each_layout(visit),
			Self::Function(signature) => {
				let parameters = signature.parameters.iter().map(|p| &p.value_type);
				(parameters
					.chain([&signature.result])
					.chain(&signature.errors))
				.for_each(|ty| ty.each_layout(visit));
			}
			Self::Task(task) => {
				([&task.result].into_iter().chain(&task.errors))
					.for_each(|ty| ty.each_layout(visit));
			}
			Self::Selection(selection) => {
				selection.owner.each_layout(visit);
				selection.item.each_layout(visit);
			}
			_ => {}
		}
	}

	/// The types written directly inside this one. A reference has none.
	pub fn each_part(&mut self, visit: &mut impl FnMut(&mut Type)) {
		match self {
			Self::Record(fields) => Arc::make_mut(fields)
				.iter_mut()
				.for_each(|f| visit(&mut f.value_type)),
			Self::Union(items) => Arc::make_mut(items).iter_mut().for_each(visit),
			Self::Tagged(tag) => {
				(Arc::make_mut(&mut tag.0).data.iter_mut()).for_each(|f| visit(&mut f.value_type))
			}
			Self::Array(item, _) | Self::Set(item) | Self::Map(item) => visit(item),
			Self::Cell(cell) => visit(&mut Arc::make_mut(cell).contents.value_type),
			Self::Function(signature) => {
				(signature.parameters.iter_mut()).for_each(|p| visit(&mut p.value_type));
				visit(&mut signature.result);
				signature.errors.iter_mut().for_each(visit);
			}
			Self::Task(task) => {
				visit(&mut task.result);
				task.errors.iter_mut().for_each(visit);
			}
			Self::Selection(selection) => {
				visit(&mut selection.owner);
				visit(&mut selection.item);
			}
			_ => {}
		}
	}
}
