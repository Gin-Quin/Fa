//! The operations on numbers that LLVM has no instruction for. An integer wider than a word comes
//! by its address, in the 256 bits that hold every type.

use core::mem::MaybeUninit;

use fa_operations::floats;
use fa_operations::integers::{self, Integer};

use crate::output::{piece, print};
use crate::text::{Text, bytes};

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

unsafe extern "C" {
	/// The power of the C library, which the interpreter calls too.
	safe fn pow(base: f64, exponent: f64) -> f64;
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_float_power(base: f64, exponent: f64) -> f64 {
	floats::power(base, exponent, |base, exponent| pow(base, exponent))
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_float_floor_divide(left: f64, right: f64) -> f64 {
	floats::floor_division(left, right).0
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_float_floor_remainder(left: f64, right: f64) -> f64 {
	floats::floor_division(left, right).1
}

/// Whether a whole text is a float, which `result` then holds.
///
/// # Safety
/// `text` is the string of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_parse_float(text: Text, result: &mut MaybeUninit<f64>) -> bool {
	// SAFETY: the caller lends the string.
	let text = str::from_utf8(unsafe { bytes(text) }).ok();
	let value = text.and_then(floats::parse);
	value.map(|value| result.write(value)).is_some()
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_print_float(value: f64) {
	piece(floats::text(value).as_bytes());
}

/// Prints a `Float32`.
#[unsafe(no_mangle)]
pub extern "C" fn fa_print_single(value: f64) {
	piece(floats::single_text(value).as_bytes());
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_print_percentage(fraction: f64) {
	piece(floats::percentage_text(fraction).as_bytes());
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::text::{fa_text_release, join};

	#[test]
	fn powers_write_their_result() {
		let [base, exponent, size] = [-3, 5, 100].map(Integer::new);
		let mut result = Integer::ZERO;
		fa_power(&base, &exponent, &mut result);
		assert_eq!(result, -243);
		fa_power_modulo(&base, &exponent, &size, &mut result);
		assert_eq!(result, 57);
	}

	#[test]
	fn floats_follow_the_language_beyond_the_c_library() {
		assert_eq!(fa_float_power(2.0, -1.0), 0.5);
		assert!(fa_float_power(1.0, f64::NAN).is_nan());
		assert_eq!(fa_float_floor_divide(1.0, 0.1), 9.0);
		assert_eq!(fa_float_floor_remainder(-1.0, 4.0), 3.0);
	}

	#[test]
	fn only_a_whole_text_is_a_float() {
		for (text, expected) in [
			(&b"-2.5e1"[..], Some(-25.0)),
			(b"2.5 ", None),
			(b"\xed\xa0\x80", None),
		] {
			let text = join([text, &[]]);
			let mut result = MaybeUninit::uninit();
			// SAFETY: the string is new and released once. A true answer promises the float.
			unsafe {
				let found = fa_parse_float(text, &mut result).then(|| result.assume_init());
				assert_eq!(found, expected);
				fa_text_release(text);
			}
		}
	}
}
