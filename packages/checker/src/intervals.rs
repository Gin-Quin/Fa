//! Range analysis (`design/checker.md` section 2.3): an interval per integer expression, and
//! the verdict on each arithmetic operation against the type its result goes to.

use crate::checked::{ArithmeticOperator, IntegerType, Target, Type};

/// Every integer the expression can give, bounds included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Interval {
	pub minimum: i128,
	pub maximum: i128,
}

/// What the checker knows about the result of an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
	/// Always in the bounds: the interval of the result.
	Impossible(Interval),
	/// Sometimes outside: the run time checks it in development builds, and a release build
	/// wraps, so the result is known by its type only (section 6.6).
	Possible,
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

	pub fn plus(self, constant: i128) -> Self {
		Interval {
			minimum: self.minimum + constant,
			maximum: self.maximum + constant,
		}
	}

	/// Every `Integer` of the target.
	pub fn bounds(target: Target) -> Self {
		let (minimum, maximum) = target.integer_bounds();
		Interval { minimum, maximum }
	}

	/// Every integer of the type.
	pub fn of(integer: IntegerType) -> Self {
		let (minimum, maximum) = integer.range();
		Interval { minimum, maximum }
	}

	/// Every value of an integer type, or of `Boolean`, which is 0 or 1. Other types have none.
	pub fn of_type(value_type: Type) -> Option<Self> {
		match value_type {
			Type::Integer(integer) => Some(Interval::of(integer)),
			Type::Boolean => Some(Interval {
				minimum: 0,
				maximum: 1,
			}),
			_ => None,
		}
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
}

// The operands are always inside the bounds of a target, at most 2^63 in magnitude, so every
// exact result below fits in an `i128`.

/// The interval of `-operand`, checked against `range`.
pub fn negate(operand: Interval, range: Interval) -> Verdict {
	verdict(
		Interval {
			minimum: -operand.maximum,
			maximum: -operand.minimum,
		},
		range,
	)
}

/// The exact interval of `left operator right`.
pub fn arithmetic(operator: ArithmeticOperator, left: Interval, right: Interval) -> Interval {
	match operator {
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
	}
}

pub fn verdict(exact: Interval, range: Interval) -> Verdict {
	if range.contains(exact) {
		Verdict::Impossible(exact)
	} else if range.is_disjoint(exact) {
		Verdict::Certain(exact)
	} else {
		Verdict::Possible
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::checked::IntegerBase;

	const JAVASCRIPT_MAXIMUM: i128 = (1 << 53) - 1;

	fn checked_arithmetic(
		operator: ArithmeticOperator,
		left: Interval,
		right: Interval,
		range: Interval,
	) -> Verdict {
		verdict(arithmetic(operator, left, right), range)
	}

	fn between(minimum: i128, maximum: i128) -> Interval {
		Interval { minimum, maximum }
	}

	#[test]
	fn the_sum_of_two_literals_is_exact() {
		let verdict = checked_arithmetic(
			ArithmeticOperator::Add,
			Interval::exact(1),
			Interval::exact(2),
			Interval::bounds(Target::JavaScript),
		);
		assert_eq!(verdict, Verdict::Impossible(Interval::exact(3)));
	}

	#[test]
	fn a_result_is_checked_against_the_range_of_its_type() {
		let int8 = Interval::of(IntegerBase::Int8.whole(Target::Native));
		let verdict = checked_arithmetic(ArithmeticOperator::Add, int8, int8, int8);
		assert_eq!(verdict, Verdict::Possible);
		let verdict = checked_arithmetic(
			ArithmeticOperator::Add,
			Interval::exact(100),
			Interval::exact(100),
			int8,
		);
		assert_eq!(verdict, Verdict::Certain(Interval::exact(200)));
	}

	#[test]
	fn a_product_takes_the_extremes_of_the_four_corners() {
		let verdict = checked_arithmetic(
			ArithmeticOperator::Multiply,
			between(-2, 3),
			between(-5, 4),
			Interval::bounds(Target::Native),
		);
		assert_eq!(verdict, Verdict::Impossible(between(-15, 12)));
	}

	#[test]
	fn a_subtraction_crosses_its_bounds() {
		let verdict = checked_arithmetic(
			ArithmeticOperator::Subtract,
			between(0, 10),
			between(1, 5),
			Interval::bounds(Target::Native),
		);
		assert_eq!(verdict, Verdict::Impossible(between(-5, 9)));
	}

	#[test]
	fn a_result_that_may_leave_the_bounds_is_possible() {
		let verdict = checked_arithmetic(
			ArithmeticOperator::Add,
			Interval::bounds(Target::JavaScript),
			Interval::exact(1),
			Interval::bounds(Target::JavaScript),
		);
		assert_eq!(verdict, Verdict::Possible);
	}

	#[test]
	fn a_result_always_outside_the_bounds_is_certain() {
		let verdict = checked_arithmetic(
			ArithmeticOperator::Add,
			Interval::exact(JAVASCRIPT_MAXIMUM),
			Interval::exact(1),
			Interval::bounds(Target::JavaScript),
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
			negate(smallest, Interval::bounds(Target::Native)),
			Verdict::Certain(Interval::exact(-(i64::MIN as i128)))
		);
	}

	#[test]
	fn the_largest_products_fit_in_the_computation() {
		let bounds = Interval::bounds(Target::Native);
		let verdict = checked_arithmetic(ArithmeticOperator::Multiply, bounds, bounds, bounds);
		assert_eq!(verdict, Verdict::Possible);
	}

	#[test]
	fn the_hull_holds_both_intervals() {
		assert_eq!(between(1, 3).hull(between(-4, 2)), between(-4, 3));
	}
}
