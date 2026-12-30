//! Integers of any size: immutable blocks shared by their copies.

use core::cmp::Ordering;
use core::hint::black_box;
use core::ptr::null_mut;
use core::slice;

use fa_operations::big_integers::{self, BigInt, Sign};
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

/// An integer, as the program stores it. The address is null only in an empty slot.
pub type Number = *mut Header;

/// # Safety
/// `number` is the integer of a live slot.
unsafe fn read(number: Number) -> BigInt {
	// SAFETY: a live integer has its header, then its digits.
	let (length, digits) = unsafe {
		let length = (*number).length;
		let digits = slice::from_raw_parts(number.add(1).cast(), length.unsigned_abs());
		(length, digits)
	};
	let sign = match length.cmp(&0) {
		Ordering::Less => Sign::Minus,
		Ordering::Equal => Sign::NoSign,
		Ordering::Greater => Sign::Plus,
	};
	BigInt::from_slice(sign, digits)
}

fn write(value: &BigInt) -> Number {
	let digits = value.iter_u32_digits();
	let length = digits.len() as isize;
	let size = size_with_header(size_of::<Header>(), digits.len() * size_of::<u32>());
	let number = allocate(size).cast::<Header>().as_ptr();
	// SAFETY: the block has room for the header, then for the digits.
	unsafe {
		number.write(Header {
			owners: Owners::one(),
			length: if value.sign() == Sign::Minus {
				-length
			} else {
				length
			},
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
	// SAFETY: the block starts with its owners.
	unsafe { share(number) }
}

/// # Safety
/// `number` is null or the integer of a live slot, which is empty afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_big_release(number: Number) {
	// SAFETY: the block starts with its owners.
	unsafe { give_back(number) }
}

/// # Safety
/// Both are integers of live slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_big_compute(operator: Operator, left: Number, right: Number) -> Number {
	// SAFETY: the caller lends both integers.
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
	// SAFETY: the caller lends both integers.
	unsafe { read(left).cmp(&read(right)) as i32 }
}

/// # Safety
/// `number` is the integer of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_hash_big(number: Number) -> u64 {
	// SAFETY: the caller lends the integer.
	let value = unsafe { read(number) };
	let sign = u64::from(value.sign() == Sign::Minus);
	(value.iter_u64_digits()).fold(sign, |hash, digit| fa_hash_pair(hash, digit))
}

#[unsafe(no_mangle)]
pub extern "C" fn fa_big_from_integer(value: &Integer) -> Number {
	write(&big_integers::from_integer(*value))
}

/// The checker proved that a type of 128 bits holds the integer.
///
/// # Safety
/// `number` is the integer of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_big_to_integer(number: Number, result: &mut Integer) {
	// SAFETY: the caller lends the integer.
	let value = unsafe { read(number) };
	*result = big_integers::to_integer(&value).expect("a proven range");
}

/// # Safety
/// `number` is the integer of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_big_to_float(number: Number) -> f64 {
	// SAFETY: the caller lends the integer.
	let value = unsafe { read(number) };
	big_integers::to_float(&value)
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
	text.map_or(null_mut(), |text| write(&big_integers::parse(text)))
}

/// # Safety
/// `number` is the integer of a live slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_print_big(number: Number) {
	// SAFETY: the caller lends the integer.
	print(unsafe { read(number) });
}

#[cfg(test)]
mod tests {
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

	#[test]
	fn a_block_keeps_the_sign_and_the_digits() {
		let large: BigInt = BigInt::from(u128::MAX) * 7;
		for value in [BigInt::ZERO, 1.into(), (-1).into(), large.clone(), -large] {
			assert_eq!(take(write(&value)), value);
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
