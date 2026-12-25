//! A layout table owns finite type descriptions. A reference in an actual
//! function can reveal one level for a field or array access. Its children
//! point back to the table, never to the expanded parent.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, OnceLock};

use super::{Kind, Type};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layouts(Arc<[Type]>);

#[derive(Clone)]
pub struct Recursive(Arc<Edge>);

struct Edge {
	index: usize,
	table: Layouts,
	expanded: OnceLock<Type>,
}

impl PartialEq for Recursive {
	fn eq(&self, other: &Self) -> bool {
		self.index() == other.index() && self.0.table == other.0.table
	}
}
impl Eq for Recursive {}
impl Hash for Recursive {
	fn hash<H: Hasher>(&self, state: &mut H) {
		self.index().hash(state);
	}
}
impl fmt::Debug for Recursive {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "Rec<{}>", self.index())
	}
}

impl Layouts {
	pub fn new(definitions: Vec<Type>) -> Self {
		Self(definitions.into())
	}
	pub fn definitions(&self) -> &[Type] {
		&self.0
	}

	pub fn reference(&self, index: usize) -> Type {
		Type::Recursive(Recursive(Arc::new(Edge {
			index,
			table: self.clone(),
			expanded: OnceLock::new(),
		})))
	}

	/// All fields of a record must be constructible. A union only needs
	/// one constructible alternative, and an empty collection is finite.
	pub(crate) fn valid(&self) -> bool {
		fn finite(ty: &Type, ready: &[bool]) -> bool {
			match ty {
				Type::Recursive(edge) => ready.get(edge.index()).copied().unwrap_or(false),
				Type::Record(fields) => fields.iter().all(|f| finite(&f.value_type, ready)),
				Type::Tagged(tag) => tag.data().is_none_or(|t| finite(t, ready)),
				Type::Union(items) => items.iter().any(|t| finite(t, ready)),
				_ => true,
			}
		}
		let mut ready = vec![false; self.0.len()];
		loop {
			let mut changed = false;
			for (i, ty) in self.0.iter().enumerate() {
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
	pub fn index(&self) -> usize {
		self.0.index
	}
	pub(crate) fn belongs_to(&self, table: &Layouts) -> bool {
		self.0.table == *table && self.index() < table.0.len()
	}

	pub(super) fn kind(&self) -> Option<Kind<'_>> {
		// During construction the unlinked layout has no type context.
		// Union order is established again when attaching it.
		match self.0.table.0.get(self.index()) {
			Some(ty @ (Type::Record(_) | Type::Tagged(_) | Type::Array(..))) => ty.kind(),
			_ => Some(Kind::Object),
		}
	}

	fn expand(&self) -> &Type {
		self.0.expanded.get_or_init(|| {
			let table = &self.0.table;
			let Some(ty @ (Type::Record(_) | Type::Tagged(_) | Type::Array(..))) =
				table.0.get(self.index())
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

	fn attach(&mut self, layouts: &Layouts) {
		match self {
			Self::Recursive(r) => *self = layouts.reference(r.index()),
			Self::Record(fields) => {
				for field in fields {
					field.value_type.attach(layouts);
				}
			}
			Self::Union(items) => {
				for item in items.iter_mut() {
					item.attach(layouts);
				}
				items.sort_by(|a, b| a.kind().cmp(&b.kind()));
			}
			Self::Tagged(tag) => {
				if let Some(field) = &mut tag.data {
					field.value_type.attach(layouts);
				}
			}
			Self::Array(item, _) | Self::Set(item) | Self::Map(item) => item.attach(layouts),
			Self::Function(f) => {
				for parameter in &mut f.parameters {
					parameter.value_type.attach(layouts);
				}
				f.result.attach(layouts);
				if let Some(error) = &mut f.errors {
					error.attach(layouts);
				}
			}
			Self::Selection(s) => {
				s.owner.attach(layouts);
				s.item.attach(layouts);
			}
			_ => {}
		}
	}
}
