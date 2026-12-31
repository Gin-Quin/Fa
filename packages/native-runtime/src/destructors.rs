//! What the destructors of the program share: the values that wait for theirs, and the places
//! that a move emptied.

use alloc::vec::Vec;
use core::mem::take;
use core::ptr::fn_addr_eq;

use crate::Global;
use crate::stop::Literal;
use crate::threads::Fresh;

/// Destroys the value at an address.
type Destructor = unsafe extern "C" fn(*mut u8);

struct Children {
	/// The values that destructors left for later. The last one goes first.
	waiting: Vec<(Destructor, *mut u8)>,
	/// The destructor that the list calls, until it starts.
	called: Option<Destructor>,
}

impl Fresh for Children {
	const FRESH: Self = Self {
		waiting: Vec::new(),
		called: None,
	};
}

static CHILDREN: Global<Children> = Global::new();

/// A place whose value moved away, inside a value whose destructor runs.
struct Hole<'program> {
	place: *const u8,
	/// Tells a value from its first field, which has the same address.
	type_name: &'program [u8],
}

static HOLES: Global<Vec<Hole>> = Global::new();

/// Runs code that belongs to none of the destructors under way.
pub(crate) fn apart(code: impl FnOnce()) {
	let (children, holes) = (CHILDREN.take(), HOLES.take());
	code();
	CHILDREN.with(|known| *known = children);
	HOLES.with(|known| *known = holes);
}

/// Starts a destructor that can leave values for later. Gives the number of values that wait
/// until its end. A destructor that the list calls lets the list go on with what it leaves, so
/// that a chain of any length takes no more stack.
#[unsafe(no_mangle)]
pub extern "C" fn fa_open_destructor(destructor: Destructor) -> usize {
	CHILDREN.with(|children| match children.called.take() {
		Some(called) if fn_addr_eq(called, destructor) => usize::MAX,
		_ => children.waiting.len(),
	})
}

/// Leaves a value for later.
#[unsafe(no_mangle)]
pub extern "C" fn fa_defer_child(destructor: Destructor, place: *mut u8) {
	CHILDREN.with(|children| children.waiting.push((destructor, place)));
}

/// Destroys the values left since [`fa_open_destructor`] and those that they leave themselves.
///
/// # Safety
/// The values are still in their places.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_close_destructor(waiting: usize) {
	while let Some((destructor, place)) = CHILDREN.with(|children| {
		let child = (children.waiting.len() > waiting).then(|| children.waiting.pop());
		children.called = child.flatten().map(|(destructor, _)| destructor);
		if children.waiting.is_empty() {
			take(&mut children.waiting);
		}
		child.flatten()
	}) {
		// SAFETY: the destructor that left the value gave the one of its type.
		unsafe { destructor(place) };
	}
}

/// Lets the next destructors skip a place. A null address is no place.
#[unsafe(no_mangle)]
pub extern "C" fn fa_add_hole(place: *const u8, type_name: &'static Literal) {
	let type_name = type_name.bytes();
	HOLES.with(|holes| holes.push(Hole { place, type_name }));
}

/// Forgets the last places given to [`fa_add_hole`].
#[unsafe(no_mangle)]
pub extern "C" fn fa_remove_holes(count: usize) {
	HOLES.with(|holes| {
		holes.truncate(holes.len() - count);
		if holes.is_empty() {
			take(holes);
		}
	});
}

/// Whether the value of a place moved away.
#[unsafe(no_mangle)]
pub extern "C" fn fa_is_hole(place: *const u8, type_name: &Literal) -> bool {
	HOLES.with(|holes| {
		(holes.iter()).any(|hole| hole.place == place && hole.type_name == type_name.bytes())
	})
}

#[cfg(test)]
mod tests {
	extern crate std;

	use std::boxed::Box;
	use std::vec;
	use std::vec::Vec;

	use super::*;

	/// A value of the tests: its number and those that it leaves for later.
	struct Node {
		number: usize,
		children: Vec<Node>,
	}

	static ENDED: Global<Vec<usize>> = Global::new();

	unsafe extern "C" fn end(node: *mut u8) {
		let waiting = fa_open_destructor(end);
		// SAFETY: the list gives back the address of a node.
		let node = unsafe { &mut *node.cast::<Node>() };
		ENDED.with(|ended| ended.push(node.number));
		for child in &mut node.children {
			fa_defer_child(end, (&raw mut *child).cast());
		}
		// SAFETY: the nodes live until the end of the test.
		unsafe { fa_close_destructor(waiting) };
	}

	fn node(number: usize, children: Vec<Node>) -> Node {
		Node { number, children }
	}

	#[test]
	fn the_last_child_goes_first_with_its_own_ones() {
		let mut tree = node(
			1,
			vec![
				node(5, vec![]),
				node(2, vec![node(4, vec![]), node(3, vec![])]),
			],
		);
		// SAFETY: the tree lives until the end of the test.
		unsafe { end((&raw mut tree).cast()) };
		assert_eq!(ENDED.with(take), [1, 2, 3, 4, 5]);
	}

	#[test]
	fn a_hole_has_a_place_and_a_type() {
		let [outer, inner] =
			["{ value: Int53 }", "Int53"].map(|name| &*Box::leak(Box::new(Literal::of(name))));
		let place = (&raw const *outer).cast();
		fa_add_hole(place, inner);
		assert!(fa_is_hole(place, inner));
		assert!(!fa_is_hole(place, outer));
		assert!(!fa_is_hole(place.wrapping_add(1), inner));
		fa_remove_holes(1);
		assert!(!fa_is_hole(place, inner));
	}
}
