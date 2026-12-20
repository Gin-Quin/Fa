//! The functions that run the checks of the operations with `or stop`. Each one computes with
//! numbers: a result outside the safe integers is always detected, because rounding never
//! brings it back inside. The exact result is then computed again with `BigInt` for the message.

use crate::tree::Helper;

/// The names of every helper, in the order of [`Helper`]. No name of the program takes one.
pub const NAMES: [&str; 5] = ["$add", "$subtract", "$multiply", "$negate", "$overflow"];

pub fn name(helper: Helper) -> &'static str {
	NAMES[helper as usize]
}

/// The JavaScript of a helper, ending with a line feed.
pub fn text(helper: Helper) -> &'static str {
	match helper {
		Helper::Add => {
			"function $add(left, right, type, place) {
	const result = left + right;
	if (!Number.isSafeInteger(result)) {
		$overflow(BigInt(left) + BigInt(right), type, place);
	}
	return result;
}
"
		}
		Helper::Subtract => {
			"function $subtract(left, right, type, place) {
	const result = left - right;
	if (!Number.isSafeInteger(result)) {
		$overflow(BigInt(left) - BigInt(right), type, place);
	}
	return result;
}
"
		}
		// `+ 0` turns the `-0` of a product into the one zero of Fa.
		Helper::Multiply => {
			"function $multiply(left, right, type, place) {
	const result = left * right + 0;
	if (!Number.isSafeInteger(result)) {
		$overflow(BigInt(left) * BigInt(right), type, place);
	}
	return result;
}
"
		}
		Helper::Negate => {
			"function $negate(value, type, place) {
	const result = 0 - value;
	if (!Number.isSafeInteger(result)) {
		$overflow(-BigInt(value), type, place);
	}
	return result;
}
"
		}
		Helper::Overflow => {
			"function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\\n  at ${place}`);
	process.exit(101);
}
"
		}
	}
}
