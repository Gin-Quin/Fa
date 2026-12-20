//! Range analysis of level 0 (`design/checker.md` section 2.3): an interval per integer
//! expression, and the verdict on each arithmetic operation.

use crate::checked::{ArithmeticOperator, Target};

/// Every integer the expression can give, bounds included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interval {
	pub minimum: i128,
	pub maximum: i128,
}

/// What the checker knows about the result of an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
	/// Always in the bounds: the interval of the result.
	Impossible(Interval),
	/// Sometimes outside: the run time checks it, so after it the result is in this interval.
	Possible(Interval),
	/// Always outside the bounds: an error of the program.
	Certain(Interval),
}

impl Interval {
	pub fn exact(value: i128) -> Self {
		Interval {
			minimum: value,
			maximum: value,
		}
	}

	/// Every `Integer` of the target.
	pub fn bounds(target: Target) -> Self {
		let (minimum, maximum) = target.integer_bounds();
		Interval { minimum, maximum }
	}

	/// The smallest interval that holds both.
	pub fn hull(self, other: Interval) -> Self {
		Interval {
			minimum: self.minimum.min(other.minimum),
			maximum: self.maximum.max(other.maximum),
		}
	}

	pub fn contains(self, other: Interval) -> bool {
		self.minimum <= other.minimum && other.maximum <= self.maximum
	}

	pub fn is_disjoint(self, other: Interval) -> bool {
		self.maximum < other.minimum || other.maximum < self.minimum
	}

	fn intersection(self, other: Interval) -> Self {
		Interval {
			minimum: self.minimum.max(other.minimum),
			maximum: self.maximum.min(other.maximum),
		}
	}
}

// The operands are always inside the bounds of a target, at most 2^63 in magnitude, so every
// exact result below fits in an `i128`.

/// The interval of `-operand`.
pub fn negate(operand: Interval, target: Target) -> Verdict {
	verdict(
		Interval {
			minimum: -operand.maximum,
			maximum: -operand.minimum,
		},
		target,
	)
}

/// The interval of `left operator right`.
pub fn arithmetic(
	operator: ArithmeticOperator,
	left: Interval,
	right: Interval,
	target: Target,
) -> Verdict {
	let exact = match operator {
		ArithmeticOperator::Add => Interval {
			minimum: left.minimum + right.minimum,
			maximum: left.maximum + right.maximum,
		},
		ArithmeticOperator::Subtract => Interval {
			minimum: left.minimum - right.maximum,
			maximum: left.maximum - right.minimum,
		},
		ArithmeticOperator::Multiply => {
			let products = [
				left.minimum * right.minimum,
				left.minimum * right.maximum,
				left.maximum * right.minimum,
				left.maximum * right.maximum,
			];
			Interval {
				minimum: products.into_iter().min().unwrap_or(0),
				maximum: products.into_iter().max().unwrap_or(0),
			}
		}
	};
	verdict(exact, target)
}

fn verdict(exact: Interval, target: Target) -> Verdict {
	let bounds = Interval::bounds(target);
	if bounds.contains(exact) {
		Verdict::Impossible(exact)
	} else if bounds.is_disjoint(exact) {
		Verdict::Certain(exact)
	} else {
		Verdict::Possible(exact.intersection(bounds))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const JAVASCRIPT_MAXIMUM: i128 = (1 << 53) - 1;

	fn between(minimum: i128, maximum: i128) -> Interval {
		Interval { minimum, maximum }
	}

	#[test]
	fn the_sum_of_two_literals_is_exact() {
		let verdict = arithmetic(
			ArithmeticOperator::Add,
			Interval::exact(1),
			Interval::exact(2),
			Target::JavaScript,
		);
		assert_eq!(verdict, Verdict::Impossible(Interval::exact(3)));
	}

	#[test]
	fn a_product_takes_the_extremes_of_the_four_corners() {
		let verdict = arithmetic(
			ArithmeticOperator::Multiply,
			between(-2, 3),
			between(-5, 4),
			Target::Native,
		);
		assert_eq!(verdict, Verdict::Impossible(between(-15, 12)));
	}

	#[test]
	fn a_subtraction_crosses_its_bounds() {
		let verdict = arithmetic(
			ArithmeticOperator::Subtract,
			between(0, 10),
			between(1, 5),
			Target::Native,
		);
		assert_eq!(verdict, Verdict::Impossible(between(-5, 9)));
	}

	#[test]
	fn a_result_that_may_leave_the_bounds_is_possible_and_clamped() {
		let verdict = arithmetic(
			ArithmeticOperator::Add,
			Interval::bounds(Target::JavaScript),
			Interval::exact(1),
			Target::JavaScript,
		);
		assert_eq!(
			verdict,
			Verdict::Possible(between(-JAVASCRIPT_MAXIMUM + 1, JAVASCRIPT_MAXIMUM))
		);
	}

	#[test]
	fn a_result_always_outside_the_bounds_is_certain() {
		let verdict = arithmetic(
			ArithmeticOperator::Add,
			Interval::exact(JAVASCRIPT_MAXIMUM),
			Interval::exact(1),
			Target::JavaScript,
		);
		assert_eq!(
			verdict,
			Verdict::Certain(Interval::exact(JAVASCRIPT_MAXIMUM + 1))
		);
	}

	#[test]
	fn negating_the_smallest_native_integer_overflows() {
		let smallest = Interval::exact(i64::MIN as i128);
		assert_eq!(
			negate(smallest, Target::Native),
			Verdict::Certain(Interval::exact(-(i64::MIN as i128)))
		);
	}

	#[test]
	fn the_largest_products_fit_in_the_computation() {
		let bounds = Interval::bounds(Target::Native);
		let verdict = arithmetic(ArithmeticOperator::Multiply, bounds, bounds, Target::Native);
		assert_eq!(verdict, Verdict::Possible(bounds));
	}

	#[test]
	fn the_hull_holds_both_intervals() {
		assert_eq!(between(1, 3).hull(between(-4, 2)), between(-4, 3));
	}
}
