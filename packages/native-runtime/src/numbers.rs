//! The operations on numbers that LLVM has no instruction for. An integer wider than a word comes
//! by its address, in the 256 bits that hold every type.

use fa_operations::integers::{self, Integer};

use crate::output::print;

/// A power, or the end of the 256 bits on its side.
#[unsafe(no_mangle)]
pub extern "C" fn fa_power(base: &Integer, exponent: &Integer, result: &mut Integer) {
	*result = integers::saturating_power(*base, *exponent);
}

/// The remainder of a power divided by `size`, from zero up.
#[unsafe(no_mangle)]
pub extern "C" fn fa_power_modulo(
	base: &Integer,
	exponent: &Integer,
	size: &Integer,
	result: &mut Integer,
) {
	*result = integers::modular_power(*base, *exponent, *size);
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_print_wide_integer(value: &Integer) {
	print(value);
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn powers_write_their_result() {
		let [base, exponent, size] = [-3, 5, 100].map(Integer::new);
		let mut result = Integer::ZERO;
		fa_power(&base, &exponent, &mut result);
		assert_eq!(result, -243);
		fa_power_modulo(&base, &exponent, &size, &mut result);
		assert_eq!(result, 57);
	}
}
