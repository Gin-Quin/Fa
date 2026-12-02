//! Evaluated value provenance, shared by escapes and reference results.
use crate::flow::Step;
use crate::ids::{DeclKey, NodeId, PathId, PlaceId, SymbolId};
use crate::intern::Interner;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CallableOrigin {
	Local(NodeId),
	External {
		key: DeclKey,
		reference: Option<PathId>,
	},
	/// The value of a function-typed parameter: the caller's function, which
	/// the parameter's function keeps when it reaches a place that outlives
	/// the call (`check/callbacks.rs`).
	Parameter(SymbolId),
}
impl CallableOrigin {
	pub fn local(self) -> Option<NodeId> {
		match self {
			Self::Local(node) => Some(node),
			Self::External { .. } | Self::Parameter(_) => None,
		}
	}
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClosureOrigin {
	pub projection: Vec<Step>,
	pub callable: CallableOrigin,
}

impl ClosureOrigin {
	/// The closure stored below `steps` of a value. A parameter's closures may
	/// be anywhere in its value: below its projection, it matches every step
	/// (`project_origins`).
	pub fn prefix(&mut self, steps: &[Step]) {
		self.projection.splice(0..0, steps.iter().copied());
	}

	/// The closure somewhere in a value whose shape a transfer changed (a
	/// reversed or filtered collection, a popped item, a rest, a map's
	/// values): once the projections of what holds that value are used up,
	/// every projection keeps it.
	pub fn anywhere(mut self) -> Self {
		self.projection = vec![Step::Child];
		self
	}

	pub fn is_anywhere(&self) -> bool {
		self.projection.first() == Some(&Step::Child)
	}
}

/// An unknown returned place is somewhere below this owner. A formal root
/// preserves the identity of an explicitly borrowed parameter inside its body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ReferenceBound {
	pub place: PlaceId,
	pub formal: Option<SymbolId>,
}

/// Empty is unreachable/absent; `owned` preserves a non-borrowed alternative
/// when joining it with a borrowed branch.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ValueOrigins {
	pub places: Vec<PlaceId>,
	pub bounds: Vec<ReferenceBound>,
	pub readonly: bool,
	/// A reference that may designate nothing: the lookup that may have
	/// found nothing (`RefState::absent`).
	pub absent: Option<NodeId>,
	pub owned: bool,
	/// A user-call result whose physical projection is not known here.
	pub opaque: bool,
	pub closures: Vec<ClosureOrigin>,
}

impl ValueOrigins {
	const fn with_owned(owned: bool) -> Self {
		Self {
			places: Vec::new(),
			bounds: Vec::new(),
			readonly: false,
			absent: None,
			owned,
			opaque: false,
			closures: Vec::new(),
		}
	}

	pub const fn owned() -> Self {
		Self::with_owned(true)
	}

	pub fn join(&mut self, other: &Self) {
		self.owned |= other.owned;
		self.opaque |= other.opaque;
		self.readonly |= other.readonly;
		self.absent = self.absent.or(other.absent);
		self.bounds.extend_from_slice(&other.bounds);
		self.bounds.sort_unstable();
		self.bounds.dedup();
		self.places.extend_from_slice(&other.places);
		self.places.sort_unstable();
		self.places.dedup();
		self.closures.extend_from_slice(&other.closures);
		self.closures.sort_unstable();
		self.closures.dedup();
	}
	pub fn copied(&self) -> Self {
		Self {
			places: Vec::new(),
			bounds: Vec::new(),
			readonly: false,
			absent: None,
			owned: true,
			opaque: false,
			closures: self.closures.clone(),
		}
	}
}

static EMPTY_ORIGINS: ValueOrigins = ValueOrigins::with_owned(false);
static OWNED_ORIGINS: ValueOrigins = ValueOrigins::with_owned(true);

#[derive(Default)]
pub struct OriginStore(Interner<ValueOrigins>);
impl OriginStore {
	/// Sentinel for a node with no recorded origins in the per-node column.
	pub const ABSENT: u32 = 0;
	/// The empty default [`ValueOrigins`] (unreachable or absent, not owned).
	pub const EMPTY: u32 = 1;
	/// A fresh owned value with no places, bounds, closures or extra flags.
	pub const OWNED: u32 = 2;
	const FIRST_INTERNED: u32 = 3;

	pub fn intern(&mut self, value: ValueOrigins) -> u32 {
		if value.places.is_empty()
			&& value.bounds.is_empty()
			&& !value.readonly
			&& value.absent.is_none()
			&& !value.opaque
			&& value.closures.is_empty()
		{
			return if value.owned {
				Self::OWNED
			} else {
				Self::EMPTY
			};
		}
		self.0
			.intern(value)
			.checked_add(Self::FIRST_INTERNED)
			.expect("origin store overflow")
	}
	pub fn get(&self, value: u32) -> &ValueOrigins {
		match value {
			Self::EMPTY => &EMPTY_ORIGINS,
			Self::OWNED => &OWNED_ORIGINS,
			other => self.0.resolve(
				other
					.checked_sub(Self::FIRST_INTERNED)
					.expect("absent value-origin id"),
			),
		}
	}
	pub fn join(&mut self, left: u32, right: u32) -> u32 {
		if left == right || right == Self::EMPTY {
			return left;
		}
		if left == Self::EMPTY {
			return right;
		}
		if left == Self::OWNED && self.get(right).owned {
			return right;
		}
		if right == Self::OWNED && self.get(left).owned {
			return left;
		}
		let mut value = self.get(left).clone();
		value.join(self.get(right));
		self.intern(value)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn constant_origins_skip_interner_and_short_circuit_joins() {
		let mut store = OriginStore::default();
		let owned = ValueOrigins {
			owned: true,
			..ValueOrigins::default()
		};
		assert_eq!(store.intern(ValueOrigins::default()), OriginStore::EMPTY);
		assert_eq!(store.intern(owned.clone()), OriginStore::OWNED);
		assert_eq!(store.get(OriginStore::EMPTY), &ValueOrigins::default());
		assert_eq!(store.get(OriginStore::OWNED), &owned);
		assert_eq!(
			store.join(OriginStore::EMPTY, OriginStore::OWNED),
			OriginStore::OWNED
		);
		assert_eq!(
			store.join(OriginStore::OWNED, OriginStore::EMPTY),
			OriginStore::OWNED
		);
		assert_eq!(
			store.join(OriginStore::OWNED, OriginStore::OWNED),
			OriginStore::OWNED
		);
		assert!(store.0.is_empty());

		let borrowed = store.intern(ValueOrigins {
			places: vec![PlaceId(4)],
			..ValueOrigins::default()
		});
		assert!(borrowed >= OriginStore::FIRST_INTERNED);
		assert_eq!(
			store.intern(ValueOrigins {
				places: vec![PlaceId(4)],
				..ValueOrigins::default()
			}),
			borrowed
		);
		assert_eq!(store.join(OriginStore::EMPTY, borrowed), borrowed);
		assert_eq!(store.join(borrowed, OriginStore::EMPTY), borrowed);
		assert_eq!(store.0.len(), 1);

		let mixed = store.join(borrowed, OriginStore::OWNED);
		assert_ne!(mixed, borrowed);
		assert_ne!(mixed, OriginStore::OWNED);
		assert_eq!(store.join(OriginStore::OWNED, mixed), mixed);
		assert_eq!(store.join(mixed, OriginStore::OWNED), mixed);
		assert_eq!(store.0.len(), 2);
	}

	#[test]
	#[should_panic(expected = "absent value-origin id")]
	fn absent_id_panics_on_lookup() {
		let store = OriginStore::default();
		let _ = store.get(OriginStore::ABSENT);
	}
}
