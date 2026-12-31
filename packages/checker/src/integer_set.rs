//! A set of integers as sorted, disjoint, inclusive intervals.

use crate::checked::Integer;
use crate::intervals::Interval;

#[derive(Clone)]
pub struct IntegerSet(Vec<Interval>);

impl IntegerSet {
	pub fn new(range: Interval) -> Self {
		Self(vec![range])
	}

	/// The members of values, in any order.
	pub fn from_values(values: impl IntoIterator<Item = Integer>) -> Self {
		Self::from_intervals(values.into_iter().map(Interval::exact))
	}

	/// The members of intervals in any order, which can touch, overlap or be empty.
	pub fn from_intervals(intervals: impl IntoIterator<Item = Interval>) -> Self {
		let mut parts: Vec<_> = intervals
			.into_iter()
			.filter(|part| part.minimum <= part.maximum)
			.collect();
		parts.sort_unstable_by_key(|part| part.minimum);
		parts.dedup_by(|next, previous| {
			if next.minimum > previous.maximum + 1 {
				return false;
			}
			previous.maximum = previous.maximum.max(next.maximum);
			true
		});
		Self(parts)
	}

	pub fn into_intervals(self) -> impl Iterator<Item = Interval> {
		self.0.into_iter()
	}

	pub fn is_empty(&self) -> bool {
		self.0.is_empty()
	}

	/// The first run of consecutive members inside the given interval.
	pub fn first_in(&self, range: Interval) -> Option<Interval> {
		self.0.iter().find_map(|part| part.overlap(range))
	}

	pub fn intersection(&self, other: &Self) -> Self {
		let shared = |part: Interval| other.0.iter().filter_map(move |&range| part.overlap(range));
		Self(self.0.iter().copied().flat_map(shared).collect())
	}

	/// The other integers of a range.
	pub fn complement(self, range: Interval) -> Self {
		let mut others = Self::new(range);
		for part in self.0 {
			others.remove(part);
		}
		others
	}

	/// Remove an interval and say whether the set changed. Only the two ends of
	/// the removed interval can cut through a run.
	pub fn remove(&mut self, range: Interval) -> bool {
		let start = self.0.partition_point(|part| part.maximum < range.minimum);
		let end = self.0.partition_point(|part| part.minimum <= range.maximum);
		if start >= end {
			return false;
		}
		let minimum = self.0[start].minimum;
		let maximum = self.0[end - 1].maximum;
		let left = (minimum < range.minimum).then(|| Interval {
			minimum,
			maximum: range.minimum - 1,
		});
		let right = (maximum > range.maximum).then(|| Interval {
			minimum: range.maximum + 1,
			maximum,
		});
		self.0.splice(start..end, left.into_iter().chain(right));
		true
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn range(minimum: i128, maximum: i128) -> Interval {
		Interval {
			minimum: minimum.into(),
			maximum: maximum.into(),
		}
	}

	#[test]
	fn consecutive_values_form_one_run() {
		let mut numbers = IntegerSet::from_values([9, 2, 0, 1].into_iter().map(Integer::from));
		assert_eq!(numbers.first_in(range(0, 9)), Some(range(0, 2)));
		assert!(numbers.remove(range(0, 2)));
		assert_eq!(numbers.first_in(range(0, 9)), Some(Interval::exact(9)));
	}

	#[test]
	fn removing_a_middle_then_both_ends_leaves_nothing() {
		let mut numbers = IntegerSet::new(range(0, 10));
		assert!(numbers.remove(Interval::exact(5)));
		assert!(!numbers.remove(Interval::exact(5)));
		assert_eq!(numbers.first_in(range(2, 8)), Some(range(2, 4)));
		assert!(numbers.remove(range(-5, 4)));
		assert_eq!(numbers.first_in(range(0, 5)), None);
		assert_eq!(numbers.first_in(range(5, 8)), Some(range(6, 8)));
		assert!(numbers.remove(range(6, 12)));
		assert!(numbers.is_empty());
		assert!(!numbers.remove(range(0, 10)));
	}

	#[test]
	fn one_removal_can_cut_across_several_runs() {
		let whole = range(i128::MIN, i128::MAX);
		let mut numbers = IntegerSet::new(whole);
		numbers.remove(range(1, 3));
		numbers.remove(range(7, 9));
		assert!(numbers.remove(range(-1, 10)));
		assert_eq!(numbers.0, [range(i128::MIN, -2), range(11, i128::MAX)]);
		assert!(numbers.remove(whole));
		assert!(numbers.is_empty());
	}
}
