//! Operations on floats that no processor has an instruction for, and their text. All of them
//! compute in binary64.

use alloc::format;
use alloc::string::{String, ToString};

/// The text of `String(value)` in JavaScript: fixed notation in [1e-6, 1e21), and both zeros
/// alike.
pub fn text(value: f64) -> String {
	if value == 0.0 {
		return "0".into();
	}
	if value.is_nan() {
		return "NaN".into();
	}
	if value.is_infinite() {
		let text = if value > 0.0 { "Infinity" } else { "-Infinity" };
		return text.into();
	}
	let fixed = (1e-6..1e21).contains(&value.abs());
	let mut text = if fixed {
		value.to_string()
	} else {
		format!("{value:e}")
	};
	// Rust's shortest conversion rounds ties up. At the same precision, explicit
	// rounding picks the even digit. Keep it only if it still rounds back.
	if let Some((_, fraction)) = text.split_once('.') {
		let precision = fraction.find('e').unwrap_or(fraction.len());
		let rounded = if fixed {
			format!("{value:.precision$}")
		} else {
			format!("{value:.precision$e}")
		};
		if rounded.parse() == Ok(value) {
			text = rounded;
		}
	}
	if value.abs() >= 1e21 {
		text = text.replace('e', "e+");
	}
	text
}

/// The first of the roundings of a binary32 value to 1, 2, … 9 significant digits that reads back
/// as the same value, printed as that binary64 value prints.
pub fn single_text(value: f64) -> String {
	let mut digits = 1;
	while digits < 9 && f64::from(to_precision(value, digits) as f32) != value {
		digits += 1;
	}
	text(to_precision(value, digits))
}

/// The text of a fraction as a percentage, with 15 significant digits.
pub fn percentage_text(fraction: f64) -> String {
	text(to_precision(fraction * 100.0, 15)) + "%"
}

/// `Number(value.toPrecision(digits))` of JavaScript: the value rounded to `digits` significant
/// digits, ties away from zero. `{:.112e}` writes every digit of a binary32 value. A binary64
/// value has at most as many significant decimal digits as (2^53 - 1) * 5^1074.
fn to_precision(value: f64, digits: usize) -> f64 {
	if !value.is_finite() || value == 0.0 {
		return value;
	}
	let places = if f64::from(value as f32) == value {
		112
	} else {
		767
	};
	let exact = format!("{:.places$e}", value.abs());
	let (mantissa, exponent) = exact.split_once('e').expect("an exponent");
	let mantissa = mantissa.replace('.', "");
	let kept: u64 = mantissa[..digits].parse().expect("digits");
	let rounded = kept + u64::from(mantissa.as_bytes()[digits] >= b'5');
	let exponent: i32 = exponent.parse().expect("an exponent");
	let decimal = format!("{rounded}e{}", exponent + 1 - digits as i32);
	decimal.parse::<f64>().expect("a decimal").copysign(value)
}

/// The float that a whole text gives, or nothing. The parser of Rust also accepts `inf` and signed
/// NaNs, so the characters are checked first.
pub fn parse(text: &str) -> Option<f64> {
	let special = matches!(text, "Infinity" | "-Infinity" | "+Infinity" | "NaN");
	let decimal = |byte| matches!(byte, b'0'..=b'9' | b'.' | b'+' | b'-' | b'e' | b'E');
	if !special && !text.bytes().all(decimal) {
		return None;
	}
	text.parse().ok()
}

/// The floor quotient and the floor remainder of two floats, by the same operations as the
/// JavaScript helpers `$floorDivide` and `$floorRemainder`. The quotient comes from the remainder,
/// so that the quotient times the divisor plus the remainder gives the dividend back within
/// rounding; it is then rounded to the integer the subtraction and division left it beside.
pub fn floor_division(left: f64, right: f64) -> (f64, f64) {
	let mut remainder = left % right;
	let mut quotient = (left - remainder) / right;
	if remainder != 0.0 && (remainder < 0.0) != (right < 0.0) {
		remainder += right;
		quotient -= 1.0;
	} else {
		// A zero remainder is the positive zero.
		remainder += 0.0;
	}
	let mut whole = floor(quotient);
	if quotient - whole > 0.5 {
		whole += 1.0;
	}
	(whole, remainder)
}

/// `f64::floor`, which needs the standard library. Every step is exact.
fn floor(value: f64) -> f64 {
	let fraction = value % 1.0;
	if fraction == 0.0 || !value.is_finite() {
		return value;
	}
	let truncated = value - fraction;
	if fraction < 0.0 {
		truncated - 1.0
	} else {
		truncated
	}
}

/// The power of ECMAScript, from the function of the platform. The function differs when the
/// exponent is NaN or when the base is ±1 and the exponent infinite: both give NaN.
pub fn power(base: f64, exponent: f64, platform: impl FnOnce(f64, f64) -> f64) -> f64 {
	if exponent.is_nan() || (base.abs() == 1.0 && exponent.is_infinite()) {
		return f64::NAN;
	}
	platform(base, exponent)
}

#[cfg(test)]
mod tests {
	extern crate std;

	use super::*;

	#[test]
	fn a_text_is_the_one_of_javascript() {
		for (value, expected) in [
			(-0.0, "0"),
			(f64::NAN, "NaN"),
			(f64::NEG_INFINITY, "-Infinity"),
			(0.1 + 0.2, "0.30000000000000004"),
			(1e-6, "0.000001"),
			(-1.5e-7, "-1.5e-7"),
			(999999999999999900000.0, "999999999999999900000"),
			(1e21, "1e+21"),
			(5e-324, "5e-324"),
			(f64::MAX, "1.7976931348623157e+308"),
		] {
			assert_eq!(text(value), expected);
		}
		for (value, expected) in [
			(0.1_f32, "0.1"),
			(f32::MAX, "3.4028235e+38"),
			(131072.0 + 0.125, "131072.13"),
			(1e-45, "1e-45"),
		] {
			assert_eq!(single_text(value.into()), expected);
		}
		assert_eq!(percentage_text(0.07), "7%");
		assert_eq!(percentage_text(-1.0 / 3.0), "-33.3333333333333%");
	}

	#[test]
	fn a_text_gives_a_float_only_when_all_of_it_is_one() {
		for (given, expected) in [
			("+.5e1", 5.0),
			("1.", 1.0),
			("-0", -0.0),
			("1e999", f64::INFINITY),
			("-Infinity", f64::NEG_INFINITY),
		] {
			assert_eq!(parse(given).unwrap().to_bits(), expected.to_bits());
		}
		for given in [
			"", ".", "e5", "1e", "inf", "nan", "-NaN", "infinity", " 1", "1_0", "é",
		] {
			assert_eq!(parse(given), None, "{given}");
		}
	}

	#[test]
	fn a_floor_is_that_of_the_standard_library() {
		let mut values = std::vec![0.0, 0.3, 1.0, 1.5, 4503599627370495.5, 1e300, 5e-324];
		values.extend([f64::INFINITY, f64::MAX, 0.999_999_999_999_999_9]);
		for value in values {
			for value in [value, -value] {
				assert_eq!(floor(value).to_bits(), value.floor().to_bits(), "{value}");
			}
		}
		assert!(floor(f64::NAN).is_nan());
	}

	#[test]
	fn a_floor_quotient_agrees_with_its_remainder() {
		for (left, right, quotient, remainder) in [
			(1.0, 0.1, 9.0, 0.09999999999999995),
			(-7.0, 2.0, -4.0, 1.0),
			(7.0, -2.0, -4.0, -1.0),
			(-1.0, f64::INFINITY, -1.0, f64::INFINITY),
			(-6.0, 3.0, -2.0, 0.0),
		] {
			assert_eq!(floor_division(left, right), (quotient, remainder));
		}
		assert!(floor_division(1.0, 0.0).0.is_nan());
	}

	#[test]
	fn a_power_without_a_limit_is_no_number() {
		let platform = f64::powf;
		assert!(power(1.0, f64::NAN, platform).is_nan());
		assert!(power(-1.0, f64::INFINITY, platform).is_nan());
		assert_eq!(power(f64::NAN, 0.0, platform), 1.0);
		assert_eq!(power(2.0, -1.0, platform), 0.5);
	}
}
