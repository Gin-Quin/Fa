//! The sets of bits of a `Fields` type. Their names are strings of the program.

use core::slice;

use fa_operations::fields;
use fa_operations::integers::Integer;

use crate::output::Pieces;
use crate::text::{Text, bytes};

/// # Safety
/// `names` is the address of `count` strings of the program, one per bit.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_print_fields(bits: &Integer, names: *const Text, count: usize) {
	// SAFETY: the caller lends the strings.
	let names = unsafe { slice::from_raw_parts(names, count) }
		.iter()
		.map(|&name| unsafe { bytes(name) });
	let names = names.map(|name| str::from_utf8(name).expect("a name is UTF-8"));
	let selected = fields::selected(bits.as_u128(), names);
	fields::print(selected, &mut Pieces).expect("text grows");
}
