//! Operations on integers of up to 128 bits, signed or not, held in 256 bits.

use core::fmt::{self, Display, Formatter};

pub use ethnum::I256 as Integer;
use ethnum::U256;

/// The operations whose result can be outside the range of its destination. The generator writes
/// the number of one in the program, and the runtime reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Operator {
	Add,
	Subtract,
	Multiply,
	FloorDivide,
	FloorRemainder,
	Power,
}

/// A result that [`Integer`] does not hold, or a power that no integer type holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beyond {
	/// The product of two unsigned integers of 128 bits can take 256.
	Product(U256),
	/// Its digits could take more memory than the machine has.
	Power { base: Integer, exponent: Integer },
}

impl Display for Beyond {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		match self {
			Self::Product(product) => product.fmt(output),
			Self::Power { base, exponent } => write!(output, "{base} ** {exponent}"),
		}
	}
}

impl Operator {
	/// The mathematical result. A divisor is not zero and an exponent is not negative.
	pub fn exact(self, left: Integer, right: Integer) -> Result<Integer, Beyond> {
		Ok(match self {
			Self::Add => left + right,
			Self::Subtract => left - right,
			Self::Multiply => (left.checked_mul(right))
				.ok_or_else(|| Beyond::Product(left.unsigned_abs() * right.unsigned_abs()))?,
			Self::FloorDivide => floor_divide(left, right),
			Self::FloorRemainder => left - floor_divide(left, right) * right,
			Self::Power => {
				let power = left.checked_pow(significant(right));
				let beyond = Beyond::Power {
					base: left,
					exponent: right,
				};
				power.filter(is_fixed).ok_or(beyond)?
			}
		})
	}
}

/// Whether one of the integer types of 128 bits holds a value.
fn is_fixed(value: &Integer) -> bool {
	i128::try_from(*value).is_ok() || u128::try_from(*value).is_ok()
}

/// From 128 on, only a power of 0, 1 or -1 can fit, and only the parity of the exponent matters.
fn significant(exponent: Integer) -> u32 {
	exponent.min(128 + exponent % 2).as_u32()
}

/// A power, or the end of [`Integer`] on its side.
pub fn saturating_power(base: Integer, exponent: Integer) -> Integer {
	base.saturating_pow(significant(exponent))
}

// Euclidean division rounds down for a positive divisor. Negating both operands keeps the
// quotient.
pub fn floor_divide(number: Integer, divisor: Integer) -> Integer {
	if divisor < 0 {
		(-number).div_euclid(-divisor)
	} else {
		number.div_euclid(divisor)
	}
}

/// The remainder of a product divided by `size`, from zero up.
pub fn modular_product(left: Integer, right: Integer, size: Integer) -> Integer {
	multiply_residues(left.rem_euclid(size), right.rem_euclid(size), size)
}

/// The remainder of a power divided by `size`, from zero up. At most 128 squarings.
pub fn modular_power(base: Integer, mut exponent: Integer, size: Integer) -> Integer {
	let mut base = base.rem_euclid(size);
	let mut result = Integer::ONE.rem_euclid(size);
	while exponent > 0 {
		if exponent % 2 == 1 {
			result = multiply_residues(result, base, size);
		}
		exponent /= 2;
		base = multiply_residues(base, base, size);
	}
	result
}

/// A product fits 256 bits for each ordinary size, even that of the unsigned integers of 128 bits.
/// A range that holds both types of 128 bits is larger, so its products add up one bit at a time.
fn multiply_residues(mut left: Integer, mut right: Integer, size: Integer) -> Integer {
	if let Some(product) = left.as_u256().checked_mul(right.as_u256()) {
		return (product % size.as_u256()).as_i256();
	}
	let mut result = Integer::ZERO;
	while right > 0 {
		if right % 2 == 1 {
			result = (result + left) % size;
		}
		left = (left + left) % size;
		right >>= 1;
	}
	result
}

#[cfg(test)]
mod tests {
	extern crate std;

	use super::*;
	use std::string::ToString;

	const LOWEST: Integer = Integer::new(i128::MIN);
	const HIGHEST: Integer = Integer::from_words(0, -1);

	fn exact(operator: Operator, left: Integer, right: Integer) -> std::string::String {
		match operator.exact(left, right) {
			Ok(result) => result.to_string(),
			Err(beyond) => beyond.to_string(),
		}
	}

	#[test]
	fn every_product_of_two_integers_is_exact() {
		let squares = [
			(
				LOWEST,
				LOWEST,
				"28948022309329048855892746252171976963317496166410141009864396001978282409984",
			),
			(
				LOWEST,
				HIGHEST,
				"-57896044618658097711785492504343953926464851149359812787997104700240680714240",
			),
			(
				HIGHEST,
				HIGHEST,
				"115792089237316195423570985008687907852589419931798687112530834793049593217025",
			),
		];
		for (left, right, product) in squares {
			assert_eq!(exact(Operator::Multiply, left, right), product);
			assert_eq!(exact(Operator::Multiply, right, left), product);
		}
	}

	#[test]
	fn division_rounds_down() {
		for (left, right, quotient, remainder) in [
			(7, 2, 3, 1),
			(-7, 2, -4, 1),
			(7, -2, -4, -1),
			(-7, -2, 3, -1),
			(6, -3, -2, 0),
			(0, -3, 0, 0),
		] {
			let (left, right) = (Integer::new(left), Integer::new(right));
			assert_eq!(Operator::FloorDivide.exact(left, right).unwrap(), quotient);
			assert_eq!(
				Operator::FloorRemainder.exact(left, right).unwrap(),
				remainder
			);
		}
		let minus_one = Integer::MINUS_ONE;
		assert_eq!(floor_divide(LOWEST, minus_one), -LOWEST);
	}

	#[test]
	fn a_power_beyond_every_type_keeps_its_expression() {
		let two = Integer::new(2);
		let power = |base, exponent| exact(Operator::Power, base, exponent);
		assert_eq!(power(-two, Integer::new(127)), LOWEST.to_string());
		assert_eq!(power(two, Integer::new(127)), (-LOWEST).to_string());
		assert_eq!(power(two, Integer::new(128)), "2 ** 128");
		assert_eq!(power(two, HIGHEST), std::format!("2 ** {HIGHEST}"));
		assert_eq!(power(Integer::MINUS_ONE, HIGHEST), "-1");
		assert_eq!(power(Integer::MINUS_ONE, HIGHEST - 1), "1");
		assert_eq!(power(Integer::ZERO, Integer::ZERO), "1");
		assert_eq!(power(Integer::ZERO, HIGHEST), "0");
		assert_eq!(saturating_power(-two, HIGHEST), LOWEST * 4);
		assert_eq!(saturating_power(LOWEST, HIGHEST), Integer::MIN);
		assert_eq!(saturating_power(HIGHEST, HIGHEST), Integer::MAX);
	}

	#[test]
	fn residues_agree_with_exact_results() {
		// The size of the largest range: from the lowest signed to the highest unsigned integer.
		let sizes = [
			Integer::ONE,
			Integer::new(7),
			Integer::ONE << 128,
			HIGHEST - LOWEST + 1,
		];
		let values = [LOWEST, Integer::new(-5), Integer::ZERO, Integer::new(9)];
		for size in sizes {
			for left in values {
				for right in values {
					let product = (left * right).rem_euclid(size);
					assert_eq!(modular_product(left, right, size), product);
				}
				for exponent in 0..2 {
					let power = left.pow(exponent).rem_euclid(size);
					assert_eq!(modular_power(left, exponent.into(), size), power);
				}
				let cube = modular_product(modular_product(left, left, size), left, size);
				assert_eq!(modular_power(left, Integer::new(3), size), cube);
			}
			let last = size - 1;
			assert_eq!(modular_product(last, last, size), Integer::ONE % size);
		}
	}
}
