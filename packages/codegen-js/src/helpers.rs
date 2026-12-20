//! Helpers for arithmetic and the limits of the engine.

use crate::tree::Helper;

/// The names in the order of [`Helper`], followed by the shared arithmetic stop and the handler
/// of the limits of the engine.
pub const NAMES: [&str; 6] = [
	"$add",
	"$subtract",
	"$multiply",
	"$negate",
	"$overflow",
	"$limit",
];

pub fn name(helper: Helper) -> &'static str {
	NAMES[helper as usize]
}

pub const OVERFLOW: &str = "function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\\n  at ${place}`);
	process.exit(101);
}
";

pub const LIMIT: &str = r#"function $limit(error) {
	if (!(error instanceof RangeError)) {
		throw error;
	}
	switch (error.message) {
		case "Maximum call stack size exceeded.":
		case "Maximum call stack size exceeded":
			console.error("stop: stack overflow");
			break;
		case "Out of memory":
		case "Invalid string length":
			console.error("stop: out of memory");
			break;
		default:
			throw error;
	}
	process.exit(101);
}
"#;

#[derive(Default)]
pub struct Calls {
	with_bounds: bool,
	without_bounds: bool,
}

impl Calls {
	pub fn record(&mut self, explicit_bounds: bool) {
		self.with_bounds |= explicit_bounds;
		self.without_bounds |= !explicit_bounds;
	}
}

/// Rounding cannot bring an unsafe result back inside any supported range.
/// Only a stop needs the exact computation with `BigInt`.
pub fn text(helper: Helper, calls: Calls) -> String {
	let (operation, exact) = match helper {
		Helper::Add => ("left + right", "BigInt(left) + BigInt(right)"),
		Helper::Subtract => ("left - right", "BigInt(left) - BigInt(right)"),
		// `+ 0` turns the `-0` of a product into the one zero of Fa.
		Helper::Multiply => ("left * right + 0", "BigInt(left) * BigInt(right)"),
		Helper::Negate => ("0 - value", "-BigInt(value)"),
	};
	let operands = if helper == Helper::Negate {
		"value"
	} else {
		"left, right"
	};
	let (bounds, outside) = if calls.with_bounds {
		let bounds = if calls.without_bounds {
			", minimum = Number.MIN_SAFE_INTEGER, maximum = Number.MAX_SAFE_INTEGER"
		} else {
			", minimum, maximum"
		};
		(bounds, "result < minimum || result > maximum")
	} else {
		("", "!Number.isSafeInteger(result)")
	};
	let name = name(helper);
	format!(
		"function {name}({operands}, type, place{bounds}) {{
	const result = {operation};
	if ({outside}) {{
		$overflow({exact}, type, place);
	}}
	return result;
}}
"
	)
}
