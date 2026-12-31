//! Range analysis (`design/checker.md` section 2.3): an interval per integer expression, and
//! the verdict on each arithmetic operation against the type its result goes to.

use crate::checked::{ArithmeticOperator, Integer, IntegerType, Target, Type};

/// Every integer the expression can give, bounds included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Interval {
	pub minimum: Integer,
	pub maximum: Integer,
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
	pub fn exact(value: impl Into<Integer>) -> Self {
		let value = value.into();
		Interval {
			minimum: value,
			maximum: value,
		}
	}

	pub fn plus(self, constant: impl Into<Integer>) -> Self {
		let constant = constant.into();
		Interval {
			minimum: self.minimum + constant,
			maximum: self.maximum + constant,
		}
	}

	pub fn negated(self) -> Self {
		Interval {
			minimum: -self.maximum,
			maximum: -self.minimum,
		}
	}

	/// Every `Integer` of the target.
	pub fn bounds(target: Target) -> Self {
		let (minimum, maximum) = target.integer_bounds();
		Interval {
			minimum: minimum.into(),
			maximum: maximum.into(),
		}
	}

	/// Every integer of the type.
	pub fn of(integer: IntegerType) -> Self {
		let (minimum, maximum) = integer.range();
		Interval { minimum, maximum }
	}

	/// A float only needs a distinct origin for literal tests. Its single
	/// position carries no information about the numeric value.
	pub fn tracked(value_type: Type) -> Option<Self> {
		match value_type {
			Type::Float => Some(Interval::exact(0)),
			_ => Self::of_type(value_type),
		}
	}

	/// Scalar values, collection lengths and positions of union alternatives.
	pub fn of_type(value_type: Type) -> Option<Self> {
		match value_type {
			Type::Integer(integer) => Some(Interval::of(integer)),
			Type::BigInt => Some(Interval::big()),
			Type::Enumeration(id) => Some(Interval {
				minimum: id.minimum.into(),
				maximum: id.maximum.into(),
			}),
			Type::Array(id) if let Some(capacity) = id.capacity() => Some(Interval {
				minimum: Integer::ZERO,
				maximum: capacity.into(),
			}),
			Type::Array(_) | Type::Table(_) | Type::String => Some(Interval::lengths()),
			Type::Union(union) => Some(Interval {
				minimum: Integer::ZERO,
				maximum: Integer::from(union.length) - 1,
			}),
			Type::BooleanLiteral(value) => Some(Interval::exact(i128::from(value))),
			Type::Boolean => Some(Interval {
				minimum: Integer::ZERO,
				maximum: Integer::ONE,
			}),
			Type::None => Some(Interval::exact(0)),
			_ => None,
		}
	}

	/// The length of any array, table or string.
	pub fn lengths() -> Self {
		Interval {
			minimum: Integer::ZERO,
			maximum: Integer::ONE << 48,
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

	/// The integers that both hold.
	pub fn overlap(self, other: Interval) -> Option<Self> {
		(!self.is_disjoint(other)).then(|| Interval {
			minimum: self.minimum.max(other.minimum),
			maximum: self.maximum.min(other.maximum),
		})
	}

	pub fn is_disjoint(self, other: Interval) -> bool {
		self.maximum < other.minimum || other.maximum < self.minimum
	}
}

// Every value has magnitude below 2^128. Clamp powers and products only
// beyond all destinations, preserving their overflow verdict.

/// The interval of `-operand`, checked against `range`.
pub fn negate(operand: Interval, range: Interval) -> Verdict {
	verdict(operand.negated(), range)
}

/// The interval of `left operator right`.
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
		ArithmeticOperator::Multiply => corners(left, right, |a, b| a.saturating_mul(b)),
		ArithmeticOperator::Divide => unreachable!("true division always gives a float"),
		ArithmeticOperator::FloorDivide | ArithmeticOperator::FloorRemainder => {
			divide(operator, left, right)
		}
		ArithmeticOperator::Power => power(left, right),
	}
}

/// An operation monotone in each operand separately takes its extremes at the corners.
fn corners(
	left: Interval,
	right: Interval,
	operation: fn(Integer, Integer) -> Integer,
) -> Interval {
	let row = |number| {
		Interval::exact(operation(number, right.minimum))
			.hull(Interval::exact(operation(number, right.maximum)))
	};
	row(left.minimum).hull(row(left.maximum))
}

/// Zero is excluded, even when it lies between the bounds. Negating both operands
/// keeps the quotient and negates the remainder.
fn divide(operator: ArithmeticOperator, numbers: Interval, divisors: Interval) -> Interval {
	let part = |numbers, divisors: Interval, reflected: bool| {
		let divisors = Interval {
			minimum: divisors.minimum.max(Integer::ONE),
			..divisors
		};
		if operator == ArithmeticOperator::FloorDivide {
			return corners(numbers, divisors, Integer::div_euclid);
		}
		let result = remainder(numbers, divisors);
		if reflected { result.negated() } else { result }
	};
	let below = || part(numbers.negated(), divisors.negated(), true);
	let above = || part(numbers, divisors, false);
	if divisors.maximum <= 0 {
		below()
	} else if divisors.minimum >= 0 {
		above()
	} else {
		above().hull(below())
	}
}

/// The quotients that a remainder follows exactly. A constant divided by every divisor up to
/// its square root has as many quotients as divisors.
const EXACT_QUOTIENTS: usize = 64;

/// For positive divisors, a change of quotient across the dividend interval gives
/// every remainder. Otherwise the remainder is linear while the quotient stays fixed.
/// Past `EXACT_QUOTIENTS`, the divisors left give any remainder below them.
fn remainder(numbers: Interval, divisors: Interval) -> Interval {
	let mut divisor = divisors.maximum;
	let mut result = Interval::exact(numbers.minimum.rem_euclid(divisors.minimum));
	let mut quotients = 0;
	while divisor >= divisors.minimum && (result.minimum > 0 || result.maximum < divisor - 1) {
		let quotient = numbers.minimum.div_euclid(divisor);
		quotients += 1;
		if quotient != numbers.maximum.div_euclid(divisor) || quotients > EXACT_QUOTIENTS {
			return result.hull(Interval {
				minimum: Integer::ZERO,
				maximum: divisor - 1,
			});
		}
		// The smallest divisor for which both endpoints still give this quotient.
		let first = if quotient >= 0 {
			numbers.maximum / (quotient + 1) + 1
		} else {
			(-numbers.minimum - 1) / -quotient + 1
		}
		.max(divisors.minimum);
		result = result
			.hull(numbers.plus(-quotient * divisor))
			.hull(numbers.plus(-quotient * first));
		divisor = first - 1;
	}
	result
}

/// For each parity, only the first and last exponents matter. Include the base
/// nearest zero for even powers. Beyond 127 only the sign and parity can matter:
/// a magnitude above one already gives a result outside every target type.
fn power(bases: Interval, exponents: Interval) -> Interval {
	let at = |exponent: Integer| {
		let exponent = exponent.min(128 + exponent % 2).as_u32();
		let raise = |base: Integer| Interval::exact(base.saturating_pow(exponent));
		raise(bases.minimum)
			.hull(raise(bases.maximum))
			.hull(raise(Integer::ZERO.clamp(bases.minimum, bases.maximum)))
	};
	let mut result = at(exponents.minimum);
	if exponents.minimum < exponents.maximum {
		result = result
			.hull(at(exponents.minimum + 1))
			.hull(at(exponents.maximum - 1))
			.hull(at(exponents.maximum));
	}
	result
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
		Interval {
			minimum: minimum.into(),
			maximum: maximum.into(),
		}
	}

	#[test]
	fn the_sum_of_two_literals_is_exact() {
		let verdict = checked_arithmetic(
			ArithmeticOperator::Add,
			Interval::exact(1),
			Interval::exact(2),
			Interval::bounds(Target::Bun),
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
			Interval::bounds(Target::Bun),
			Interval::exact(1),
			Interval::bounds(Target::Bun),
		);
		assert_eq!(verdict, Verdict::Possible);
	}

	#[test]
	fn a_result_always_outside_the_bounds_is_certain() {
		let verdict = checked_arithmetic(
			ArithmeticOperator::Add,
			Interval::exact(JAVASCRIPT_MAXIMUM),
			Interval::exact(1),
			Interval::bounds(Target::Bun),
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

	fn small_intervals(minimum: i128) -> impl Iterator<Item = Interval> {
		(minimum..=4).flat_map(|start| (start..=4).map(move |end| between(start, end)))
	}

	fn brute_force(
		operator: ArithmeticOperator,
		left: Interval,
		right: Interval,
	) -> Option<Interval> {
		let mut results = Vec::new();
		for number in left.minimum.as_i128()..=left.maximum.as_i128() {
			for operand in right.minimum.as_i128()..=right.maximum.as_i128() {
				if operator == ArithmeticOperator::Power {
					results.push(number.pow(operand as u32));
				} else if operand != 0 {
					let quotient = (number as f64 / operand as f64).floor() as i128;
					results.push(if operator == ArithmeticOperator::FloorDivide {
						quotient
					} else {
						number - quotient * operand
					});
				}
			}
		}
		results
			.into_iter()
			.map(Interval::exact)
			.reduce(Interval::hull)
	}

	#[test]
	fn a_remainder_over_many_quotients_is_bounded_by_the_divisor() {
		// a prime below 2^53 and every divisor up to its square root: one quotient per divisor
		let (prime, largest) = (9_007_199_254_740_881, 94_906_265);
		let result = arithmetic(
			ArithmeticOperator::FloorRemainder,
			Interval::exact(prime),
			between(2, largest),
		);
		assert!(between(0, largest - 1).contains(result));
		for divisor in [2, 3, 1_000_003, largest - 1, largest] {
			assert!(result.contains(Interval::exact(prime % divisor)));
		}
	}

	#[test]
	fn division_remainder_and_power_reach_both_ends_of_their_intervals() {
		use ArithmeticOperator::*;
		for operator in [FloorDivide, FloorRemainder, Power] {
			for left in small_intervals(-4) {
				for right in small_intervals(if operator == Power { 0 } else { -4 }) {
					if let Some(expected) = brute_force(operator, left, right) {
						assert_eq!(
							arithmetic(operator, left, right),
							expected,
							"{left:?} {operator:?} {right:?}"
						);
					}
				}
			}
		}
	}
}
