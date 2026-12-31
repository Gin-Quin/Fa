//! An integer type is a range, and the type that it refines. The code copies types everywhere, and
//! the bounds of an integer take more room than everything else in a type: they are shared.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::sync::Mutex;
use std::{fmt, ptr};

use fa_parallel::kept;
use rustc_hash::FxHashSet;

use super::{Integer, IntegerBase, Target};

/// Two integer types are the same type when they have the same base and the same range: each one
/// has one range in the process.
#[derive(Clone, Copy)]
pub struct IntegerType(&'static IntegerRange);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IntegerRange {
	pub base: IntegerBase,
	pub minimum: Integer,
	pub maximum: Integer,
}

static KNOWN: Mutex<BTreeSet<&'static IntegerRange>> = Mutex::new(BTreeSet::new());
thread_local!(static MET: RefCell<FxHashSet<&'static IntegerRange>> = RefCell::default());

impl IntegerType {
	pub(super) fn new(range: IntegerRange) -> Self {
		Self(kept(range, &KNOWN, &MET))
	}

	/// Every integer of the type, bounds included.
	pub fn range(self) -> (Integer, Integer) {
		(self.minimum, self.maximum)
	}

	/// The name a stop prints, as the documentation writes the type: `Int8`,
	/// `Integer where self is in 0..=200`. A bound of the base is not written.
	pub fn name(self, target: Target) -> String {
		if self.minimum == self.maximum {
			return self.minimum.to_string();
		}
		let whole = self.base.whole(target);
		let name = self.base.name();
		let (minimum, maximum) = self.range();
		match (minimum == whole.minimum, maximum == whole.maximum) {
			(true, true) => name.to_string(),
			(false, true) => format!("{name} where self >= {minimum}"),
			(true, false) => format!("{name} where self <= {maximum}"),
			(false, false) => format!("{name} where self is in {minimum}..={maximum}"),
		}
	}
}

impl Deref for IntegerType {
	type Target = IntegerRange;

	fn deref(&self) -> &IntegerRange {
		self.0
	}
}

impl PartialEq for IntegerType {
	fn eq(&self, other: &Self) -> bool {
		ptr::eq(self.0, other.0)
	}
}

impl Eq for IntegerType {}

impl Hash for IntegerType {
	fn hash<H: Hasher>(&self, state: &mut H) {
		self.0.hash(state);
	}
}

impl PartialOrd for IntegerType {
	fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
		Some(self.cmp(other))
	}
}

impl Ord for IntegerType {
	fn cmp(&self, other: &Self) -> Ordering {
		self.0.cmp(other.0)
	}
}

impl fmt::Debug for IntegerType {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		self.0.fmt(formatter)
	}
}
