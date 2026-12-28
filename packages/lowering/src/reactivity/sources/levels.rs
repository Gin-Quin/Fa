//! How far each place is followed, and how the places that name each other settle it.

use std::cmp::max;

use super::super::parts::Reach;

/// Which parts of a place an observer can follow.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
	#[default]
	None,
	/// What is in a `state` field or holds one: the place itself is not declared with `state`.
	Marked,
	Full,
}

impl Level {
	pub fn follows(self, reach: Reach) -> bool {
		match self {
			Self::None => false,
			Self::Marked => reach != Reach::Beside,
			Self::Full => true,
		}
	}
}

/// A place that a name of the program designates: a local, a module value, or a parameter of the
/// functions of one signature.
#[derive(Clone, Copy, Default)]
pub struct Node {
	pub level: Level,
	/// The part nearest to a `state` field that an observer reads.
	pub read: Option<Reach>,
	/// The same for what the program changes.
	pub change: Option<Reach>,
	/// Whether something follows a change of the place.
	pub is_live: bool,
	/// Whether the function makes the source of its parameter when its caller gives none.
	pub is_own: bool,
	/// Whether an observer can look at the place of the parameter after the call.
	pub is_followed: bool,
	/// Whether the parameter is the place where a computation stores its `derived` value.
	pub is_derived: bool,
}

impl Node {
	/// Whether the program reads or changes a part that this level follows.
	pub fn uses(&self, level: Level) -> bool {
		max(self.read, self.change).is_some_and(|reach| level.follows(reach))
	}

	pub fn has_source(&self) -> bool {
		self.is_live && self.uses(self.level)
	}
}

/// A part of the first place is what the second one designates.
pub struct Edge {
	pub owner: usize,
	pub name: usize,
	pub reach: Reach,
}

impl Edge {
	/// The level of the name, from the one of the owner.
	pub fn lend(&self, owner: Level) -> Level {
		match self.reach {
			reach if !owner.follows(reach) => Level::None,
			Reach::Inside => Level::Full,
			_ => owner,
		}
	}

	/// The part of the owner that a use of this part of the name is.
	pub fn give_back(&self, used: Option<Reach>) -> Option<Reach> {
		match self.reach {
			Reach::Inside => used.and(Some(Reach::Inside)),
			_ => used,
		}
	}
}

/// In which direction something goes along the edges.
pub struct Way {
	from: fn(&Edge) -> usize,
	to: fn(&Edge) -> usize,
}

pub const DOWN: Way = Way {
	from: |edge| edge.owner,
	to: |edge| edge.name,
};

pub const UP: Way = Way {
	from: |edge| edge.name,
	to: |edge| edge.owner,
};

/// Raises the value when the other one is greater, and says whether it did.
pub fn raise<Value: Ord>(value: &mut Value, other: Value) -> bool {
	let is_raised = other > *value;
	if is_raised {
		*value = other;
	}
	is_raised
}

/// Follows each edge, then again those that leave a place which moved.
pub fn until_settled(
	edges: &mut [Edge],
	Way { from, to }: Way,
	mut follow: impl FnMut(&Edge) -> bool,
) {
	edges.sort_unstable_by_key(from);
	let mut pending: Vec<_> = (0..edges.len()).rev().collect();
	while let Some(index) = pending.pop() {
		if follow(&edges[index]) {
			let place = to(&edges[index]);
			let first = edges.partition_point(|edge| from(edge) < place);
			let leaving = edges[first..].iter().take_while(|edge| from(edge) == place);
			pending.extend((first..).zip(leaving).map(|(index, _)| index));
		}
	}
}
