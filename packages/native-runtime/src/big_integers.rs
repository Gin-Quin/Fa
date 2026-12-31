//! Integers of any size. A small one stands in the word of its slot. The others are immutable
//! blocks shared by their copies.

use core::cmp::Ordering;
use core::hint::black_box;
use core::ptr::{null_mut, without_provenance_mut};
use core::slice;

use fa_operations::big_integers::{self, BigInt, Sign, compute_machine};
use fa_operations::integers::{Integer, Operator};

use crate::hashes::fa_hash_pair;
use crate::memory::{
	Owners, allocate, fa_allocate, fa_release, give_back, share, size_with_header,
};
use crate::output::print;
use crate::text::{Text, bytes};

/// What stands before the digits, which have 32 bits each, the lowest first. A constant of the
/// program has the same form.
#[repr(C)]
pub struct Header {
	owners: Owners,
	/// The number of digits, negative for a negative integer.
	length: isize,
}

/// An integer, as the program stores it. An odd word is a small one: twice its value plus one. An
/// even one is the address of a block, which holds an integer that no word can. So every integer
/// has one form. The address is null only in an empty slot.
pub type Number = *mut Header;

/// The value of a small integer.
fn small(number: Number) -> Option<i64> {
	let word = number.addr() as i64;
	(word % 2 != 0).then_some(word >> 1)
}

fn from_small(value: i64) -> Number {
	match value.checked_mul(2) {
		Some(double) => without_provenance_mut((double + 1) as usize),
		None => write_magnitude(value < 0, value.unsigned_abs().into()),
	}
}

/// The digits of an integer in a block, and their number, negative for a negative integer.
///
/// # Safety
/// `number` is an integer in a block, which stays live for `'a`.
unsafe fn digits<'a>(number: Number) -> (isize, &'a [u32]) {
	// SAFETY: a block has its header, then its digits.
	unsafe {
		let length = (*number).length;
		let digits = slice::from_raw_parts(number.add(1).cast(), length.unsigned_abs());
		(length, digits)
	}
}

/// The value of an integer that a machine can compute with, whose block has three digits at most.
///
/// # Safety
/// `number` is the integer of a live slot.
unsafe fn wide(number: Number) -> Option<i128> {
	if let Some(value) = small(number) {
		return Some(value.into());
	}
	// SAFETY: the integer has a block.
	let (length, digits) = unsafe { digits(number) };
	(digits.len() <= 3).then(|| {
		let magnitude = (digits.iter().rev()).fold(0, |high, &low| high << 32 | i128::from(low));
		if length < 0 { -magnitude } else { magnitude }
	})
}

fn from_wide(value: i128) -> Number {
	i64::try_from(value).map_or_else(
		|_| write_magnitude(value < 0, value.unsigned_abs()),
		from_small,
	)
}

/// A block for an integer that no word can hold.
#[inline(never)]
fn write_magnitude(is_negative: bool, magnitude: u128) -> Number {
	let length = (u128::BITS - magnitude.leading_zeros()).div_ceil(32);
	let digits = (0..length).map(|index| (magnitude >> (32 * index)) as u32);
	write_digits(is_negative, digits)
}

/// # Safety
/// `number` is the integer of a live slot.
unsafe fn read(number: Number) -> BigInt {
	if let Some(value) = small(number) {
		return value.into();
	}
	// SAFETY: the integer has a block.
	let (length, digits) = unsafe { digits(number) };
	let sign = if length < 0 { Sign::Minus } else { Sign::Plus };
	BigInt::from_slice(sign, digits)
}

fn write(value: &BigInt) -> Number {
	let digits = value.iter_u32_digits();
	i64::try_from(value).map_or_else(
		|_| write_digits(value.sign() == Sign::Minus, digits),
		from_small,
	)
}

/// A block with the digits of an integer that no word can hold. The last one is not zero.
fn write_digits(is_negative: bool, digits: impl ExactSizeIterator<Item = u32>) -> Number {
	let length = digits.len() as isize;
	let size = size_with_header(size_of::<Header>(), digits.len() * size_of::<u32>());
	let number = allocate(size).cast::<Header>().as_ptr();
	// SAFETY: the block has room for the header, then for the digits.
	unsafe {
		number.write(Header {
			owners: Owners::one(),
			length: if is_negative { -length } else { length },
		});
		for (index, digit) in digits.enumerate() {
			number.add(1).cast::<u32>().add(index).write(digit);
		}
	}
	number
}

/// # Safety
/// `number` is null or the integer of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_big_copy(number: Number) -> Number {
	if small(number).is_some() || number.is_null() {
		return number;
	}
	// SAFETY: the block starts with its owners.
	unsafe { share(number) }
}

/// # Safety
/// `number` is null or the integer of a live slot, which is empty afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_big_release(number: Number) {
	if small(number).is_none() && !number.is_null() {
		// SAFETY: the block starts with its owners.
		unsafe { give_back(number) }
	}
}

/// # Safety
/// Both are integers of live slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_big_compute(operator: Operator, left: Number, right: Number) -> Number {
	let sides = small(left).zip(small(right));
	let result = sides.and_then(|(left, right)| compute_machine(operator, left, right));
	// SAFETY: the caller lends both integers.
	result.map_or_else(
		|| unsafe { compute_large(operator, left, right) },
		from_small,
	)
}

/// # Safety
/// Both are integers of live slots.
#[inline(never)]
unsafe fn compute_large(operator: Operator, left: Number, right: Number) -> Number {
	// SAFETY: the caller lends both integers.
	let sides = unsafe { wide(left).zip(wide(right)) };
	let result = sides.and_then(|(left, right)| compute_machine(operator, left, right));
	if let Some(result) = result {
		return from_wide(result);
	}
	// SAFETY: as above.
	let (left, right) = unsafe { (read(left), read(right)) };
	if operator == Operator::Power {
		find_room(big_integers::largest_size(operator, &left, &right));
	}
	write(&big_integers::compute(operator, &left, &right))
}

/// Stops at once when no memory holds a result. A power could work for hours before it finds out.
fn find_room(bits: u64) {
	let size = usize::try_from(bits / 8).unwrap_or(usize::MAX);
	// The compiler would remove a block that nothing uses.
	let block = black_box(fa_allocate(size));
	// SAFETY: the block is new.
	unsafe { fa_release(block) };
}

/// Negative, zero or positive, as the left integer is before, equal to or after the right one.
///
/// # Safety
/// Both are integers of live slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_big_order(left: Number, right: Number) -> i32 {
	// The sign is enough to compare a small integer with one in a block, which is farther from zero.
	// SAFETY: the caller lends both integers.
	let order = unsafe {
		match (small(left), small(right)) {
			(Some(left), Some(right)) => left.cmp(&right),
			(Some(_), None) => 0.cmp(&(*right).length),
			(None, Some(_)) => (*left).length.cmp(&0),
			(None, None) => compare_blocks(left, right),
		}
	};
	order as i32
}

/// # Safety
/// Both are integers in blocks.
unsafe fn compare_blocks(left: Number, right: Number) -> Ordering {
	// SAFETY: the caller lends both integers.
	let ((left_length, left), (right_length, right)) = unsafe { (digits(left), digits(right)) };
	left_length.cmp(&right_length).then_with(|| {
		let magnitudes = left.iter().rev().cmp(right.iter().rev());
		if left_length < 0 {
			magnitudes.reverse()
		} else {
			magnitudes
		}
	})
}

/// # Safety
/// `number` is the integer of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_hash_big(number: Number) -> u64 {
	if let Some(value) = small(number) {
		return value as u64;
	}
	// SAFETY: the caller lends the integer, which has a block.
	let (length, digits) = unsafe { digits(number) };
	(digits.iter()).fold(length as u64, |hash, &digit| {
		fa_hash_pair(hash, digit.into())
	})
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_big_from_integer(value: &Integer) -> Number {
	i64::try_from(*value).map_or_else(|_| write(&big_integers::from_integer(*value)), from_small)
}

/// The checker proved that a type of 128 bits holds the integer.
///
/// # Safety
/// `number` is the integer of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_big_to_integer(number: Number, result: &mut Integer) {
	*result = match small(number) {
		Some(value) => value.into(),
		None => {
			// SAFETY: the caller lends the integer.
			let value = unsafe { read(number) };
			big_integers::to_integer(&value).expect("a proven range")
		}
	};
}

/// # Safety
/// `number` is the integer of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_big_to_float(number: Number) -> f64 {
	match small(number) {
		Some(value) => value as f64,
		// SAFETY: the caller lends the integer.
		None => big_integers::to_float(&unsafe { read(number) }),
	}
}

/// The integer of a whole text, or null.
///
/// # Safety
/// `text` is the string of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_parse_integer(text: Text) -> Number {
	// SAFETY: the caller lends the string.
	let text = str::from_utf8(unsafe { bytes(text) }).ok();
	let text = text.filter(|text| big_integers::is_decimal(text));
	text.map_or(null_mut(), |text| match text.parse() {
		Ok(value) => from_small(value),
		Err(_) => write(&big_integers::parse(text)),
	})
}

/// # Safety
/// `number` is the integer of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_print_big(number: Number) {
	match small(number) {
		Some(value) => print(value),
		// SAFETY: the caller lends the integer.
		None => print(unsafe { read(number) }),
	}
}

#[cfg(test)]
mod tests {
	use alloc::vec::Vec;

	use super::*;
	use crate::text::{fa_text_release, join};

	/// The value of a number, which ends here.
	fn take(number: Number) -> BigInt {
		// SAFETY: a new number, released once.
		unsafe {
			let value = read(number);
			fa_big_release(number);
			value
		}
	}

	/// Integers on both sides of each limit of the form that they have, in order.
	fn samples() -> Vec<BigInt> {
		let ends = [
			0,
			1,
			1 << 32,
			1 << 61,
			1 << 62,
			1 << 63,
			1 << 64,
			1 << 96,
			u128::MAX >> 1,
			u128::MAX,
		];
		let mut samples: Vec<_> = (ends.into_iter())
			.map(BigInt::from)
			.flat_map(|end| [end.clone() - 1, end.clone(), end + 1])
			.flat_map(|value| [-&value, value])
			.collect();
		samples.sort();
		samples.dedup();
		samples
	}

	/// Whether the word of a slot holds an integer.
	fn is_small(value: &BigInt) -> bool {
		let limit = BigInt::from(1_u64 << 62);
		-&limit <= *value && *value < limit
	}

	#[test]
	fn a_number_keeps_the_sign_and_the_digits() {
		for value in samples() {
			let number = write(&value);
			assert_eq!(small(number).is_some(), is_small(&value));
			assert_eq!(take(number), value);
		}
	}

	/// Every form of the operands and of the result.
	#[test]
	fn operations_and_order_are_those_of_the_values() {
		let samples = samples();
		for left in &samples {
			for right in &samples {
				let [first, second] = [left, right].map(write);
				// SAFETY: both numbers live until their release.
				unsafe { assert_eq!(fa_big_order(first, second), left.cmp(right) as i32) };
				let check = |operator| {
					let expected = big_integers::compute(operator, left, right);
					// SAFETY: as above.
					let result = unsafe { fa_big_compute(operator, first, second) };
					assert_eq!(small(result).is_some(), is_small(&expected));
					assert_eq!(take(result), expected);
				};
				for operator in [Operator::Add, Operator::Subtract, Operator::Multiply] {
					check(operator);
				}
				if *right != BigInt::ZERO {
					check(Operator::FloorDivide);
					check(Operator::FloorRemainder);
				}
				if (0..=5).any(|exponent| *right == exponent.into()) {
					check(Operator::Power);
				}
				// SAFETY: nothing uses the numbers afterwards.
				unsafe {
					fa_big_release(first);
					fa_big_release(second);
				}
			}
		}
	}

	#[test]
	fn equal_integers_have_equal_hashes() {
		let hash = |value: BigInt| {
			let number = write(&value);
			// SAFETY: the number is new and released once.
			unsafe {
				let hash = fa_hash_big(number);
				fa_big_release(number);
				hash
			}
		};
		let large = BigInt::from(u128::MAX);
		assert_eq!(hash(large.clone() * 2 - &large), hash(large.clone()));
		assert_ne!(hash(-large.clone()), hash(large.clone()));
		assert_ne!(hash(large.clone() + 1), hash(large));
	}

	#[test]
	fn operations_leave_their_operands() {
		let [left, right] = [write(&(-7).into()), write(&2.into())];
		// SAFETY: both numbers live until their release.
		unsafe {
			let quotient = fa_big_compute(Operator::FloorDivide, left, right);
			assert_eq!(take(quotient), (-4).into());
			assert!(fa_big_order(left, right) < 0);
			assert_eq!(fa_big_order(left, left), 0);
			assert_eq!(fa_big_to_float(left), -7.0);
			let mut integer = Integer::ZERO;
			fa_big_to_integer(left, &mut integer);
			assert_eq!(integer, -7);
			assert_eq!(fa_big_copy(left), left);
			fa_big_release(left);
			assert_eq!(take(left), (-7).into());
			fa_big_release(right);
		}
		let power = Integer::from(1_u128 << 127);
		assert_eq!(
			take(fa_big_from_integer(&power)),
			BigInt::from(1_u128 << 127)
		);
	}

	#[test]
	fn only_a_whole_text_is_an_integer() {
		for (text, expected) in [
			(&b"-012"[..], Some(-12)),
			(b"1.5", None),
			(b"\xed\xa0\x80", None),
		] {
			let text = join([text, &[]]);
			// SAFETY: the string is new and released once.
			let number = unsafe {
				let number = fa_parse_integer(text);
				fa_text_release(text);
				number
			};
			let value = (!number.is_null()).then(|| take(number));
			assert_eq!(value, expected.map(BigInt::from));
		}
	}
}
