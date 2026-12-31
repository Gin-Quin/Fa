use std::cell::RefCell;
use std::collections::{BTreeSet, HashSet};
use std::hash::{BuildHasher, Hash};
use std::sync::{Mutex, PoisonError};
use std::thread::LocalKey;

/// Gives the value of the process that equals this one, and that never ends. It is for the few large
/// values that the code copies everywhere: a copy is then an address. A thread waits for the others
/// only for the values that it has not met yet.
pub fn kept<T: Ord + Hash, Hasher: BuildHasher>(
	value: T,
	known: &'static Mutex<BTreeSet<&'static T>>,
	met: &'static LocalKey<RefCell<HashSet<&'static T, Hasher>>>,
) -> &'static T {
	met.with_borrow_mut(|met| {
		if let Some(kept) = met.get(&value) {
			return *kept;
		}
		let mut known = known.lock().unwrap_or_else(PoisonError::into_inner);
		let kept = known.get(&value).copied().unwrap_or_else(|| {
			let kept: &'static T = Box::leak(Box::new(value));
			known.insert(kept);
			kept
		});
		met.insert(kept);
		kept
	})
}

#[cfg(test)]
mod tests {
	use std::cell::RefCell;
	use std::collections::{BTreeSet, HashSet};
	use std::ptr;
	use std::sync::Mutex;

	use super::kept;
	use crate::in_parallel;

	static KNOWN: Mutex<BTreeSet<&'static String>> = Mutex::new(BTreeSet::new());
	thread_local!(static MET: RefCell<HashSet<&'static String>> = RefCell::default());

	#[test]
	fn every_thread_has_the_same_value() {
		let kept = |number: usize| kept(number.to_string(), &KNOWN, &MET);
		let first: Vec<_> = (0..10).map(kept).collect();
		let others = in_parallel(0..1000, |number| kept(number % 10));
		assert!((others.iter().enumerate()).all(|(n, kept)| ptr::eq(*kept, first[n % 10])));
	}
}
