//! Operations on integers of any size.

pub use num_bigint::{BigInt, Sign};
use num_integer::Integer as _;
use num_traits::{CheckedNeg, PrimInt, ToPrimitive, checked_pow};

use crate::integers::{Integer, Operator};

/// The bits that a result can take at most, to find room for it first. A divisor is not zero and
/// an exponent is not negative.
pub fn largest_size(operator: Operator, left: &BigInt, right: &BigInt) -> u64 {
	match operator {
		Operator::Add | Operator::Subtract => left.bits().max(right.bits()) + 1,
		Operator::Multiply => left.bits() + right.bits(),
		Operator::FloorDivide => left.bits() + 1,
		Operator::FloorRemainder => right.bits(),
		Operator::Power => {
			let exponent = significant(left, right).map_or(u64::MAX, u64::from);
			left.bits().saturating_mul(exponent).max(1)
		}
	}
}

/// The exact result, once there is room for it.
pub fn compute(operator: Operator, left: &BigInt, right: &BigInt) -> BigInt {
	match operator {
		Operator::Add => left + right,
		Operator::Subtract => left - right,
		Operator::Multiply => left * right,
		Operator::FloorDivide => left.div_floor(right),
		Operator::FloorRemainder => left.mod_floor(right),
		Operator::Power => left.pow(significant(left, right).expect("room for the power")),
	}
}

/// The same result, when a machine integer holds it. Rare cases have no answer either.
pub fn compute_machine<Machine>(
	operator: Operator,
	left: Machine,
	right: Machine,
) -> Option<Machine>
where
	Machine: PrimInt + num_integer::Integer + CheckedNeg,
{
	// The division of the lowest integer by -1 is the only one without an answer.
	let divides = || right.checked_neg() != Some(Machine::one());
	match operator {
		Operator::Add => left.checked_add(&right),
		Operator::Subtract => left.checked_sub(&right),
		Operator::Multiply => left.checked_mul(&right),
		Operator::FloorDivide => divides().then(|| left.div_floor(&right)),
		Operator::FloorRemainder => divides().then(|| left.mod_floor(&right)),
		Operator::Power => checked_pow(left, right.to_usize()?),
	}
}

/// An exponent that gives the same power, or nothing when no memory holds the result. For the
/// bases 0, 1 and -1 only zero and the parity count.
fn significant(base: &BigInt, exponent: &BigInt) -> Option<u32> {
	if base.bits() > 1 {
		return exponent.to_u32();
	}
	Some(match exponent {
		zero if *zero == BigInt::ZERO => 0,
		odd if odd.is_odd() => 1,
		_ => 2,
	})
}

pub fn from_integer(value: Integer) -> BigInt {
	if value < 0 {
		BigInt::from(value.as_i128())
	} else {
		BigInt::from(value.as_u128())
	}
}

/// The same number, when one of the integer types of 128 bits holds it.
pub fn to_integer(value: &BigInt) -> Option<Integer> {
	let signed = value.to_i128().map(Integer::new);
	signed.or_else(|| value.to_u128().map(Integer::from))
}

/// The nearest float, infinite beyond the largest one.
pub fn to_float(value: &BigInt) -> f64 {
	value.to_f64().expect("a rounded number")
}

/// Whether a whole text is an integer: a sign or none, then decimal digits.
pub fn is_decimal(text: &str) -> bool {
	let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
	!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}

/// The integer of a text that is one.
pub fn parse(text: &str) -> BigInt {
	BigInt::parse_bytes(text.as_bytes(), 10).expect("decimal digits")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn results_are_exact_and_fit_the_announced_size() {
		for left in -9..=9_i32 {
			for right in -9..=9_i32 {
				let result = |operator| {
					let [left, right] = [left, right].map(BigInt::from);
					let result = compute(operator, &left, &right);
					assert!(result.bits() <= largest_size(operator, &left, &right));
					result
				};
				assert_eq!(result(Operator::Add), (left + right).into());
				assert_eq!(result(Operator::Subtract), (left - right).into());
				assert_eq!(result(Operator::Multiply), (left * right).into());
				if right >= 0 {
					assert_eq!(result(Operator::Power), left.pow(right as u32).into());
				}
				if right != 0 {
					let remainder = left.rem_euclid(right.abs());
					let remainder = if right < 0 && remainder > 0 {
						remainder + right
					} else {
						remainder
					};
					assert_eq!(result(Operator::FloorRemainder), remainder.into());
					let quotient = (left - remainder) / right;
					assert_eq!(result(Operator::FloorDivide), quotient.into());
				}
			}
		}
	}

	#[test]
	fn machine_integers_give_the_same_results() {
		const ENDS: [i64; 9] = [
			i64::MIN,
			-1 << 62,
			-7,
			-2,
			0,
			3,
			1 << 31,
			(1 << 62) - 1,
			i64::MAX,
		];
		let mut found = 0;
		for (left, right) in ENDS
			.iter()
			.flat_map(|left| ENDS.map(|right| (*left, right)))
		{
			let divisions = [Operator::FloorDivide, Operator::FloorRemainder];
			let others = [Operator::Add, Operator::Subtract, Operator::Multiply];
			let divisions = divisions.into_iter().filter(|_| right != 0);
			for operator in others.into_iter().chain(divisions) {
				let exact = compute(operator, &left.into(), &right.into());
				let result = compute_machine(operator, left, right);
				assert_eq!(
					result.map(BigInt::from),
					i64::try_from(&exact).ok().map(BigInt::from)
				);
				let wide = compute_machine(operator, i128::from(left), i128::from(right));
				assert_eq!(wide.map(BigInt::from), Some(exact));
				found += usize::from(result.is_some());
			}
		}
		assert!(found > 200);
	}

	#[test]
	fn the_power_of_a_unit_takes_any_exponent() {
		let huge = parse("100000000000000000000000000000000000000001");
		let power = |base: i32| compute(Operator::Power, &base.into(), &huge);
		assert_eq!(power(0), BigInt::ZERO);
		assert_eq!(power(-1), BigInt::from(-1));
		assert_eq!(largest_size(Operator::Power, &2.into(), &huge), u64::MAX);
	}

	#[test]
	fn conversions_keep_the_number() {
		for value in [
			Integer::new(i128::MIN),
			Integer::from(u128::MAX),
			Integer::ZERO,
		] {
			assert_eq!(to_integer(&from_integer(value)), Some(value));
		}
		assert_eq!(
			to_integer(&(from_integer(Integer::from(u128::MAX)) + 1)),
			None
		);
		assert_eq!(to_float(&parse("9007199254740993")), 9007199254740992.0);
		assert_eq!(to_float(&-BigInt::from(10).pow(400)), f64::NEG_INFINITY);
	}

	#[test]
	fn a_text_is_an_integer_only_as_a_whole() {
		assert!(
			["0", "+007", "-12345678901234567890123"]
				.into_iter()
				.all(is_decimal)
		);
		assert!(
			!["", "+", "--1", "1.0", "1e3", " 1", "1_0", "٣"]
				.into_iter()
				.any(is_decimal)
		);
		assert_eq!(parse("-007"), BigInt::from(-7));
	}
}
