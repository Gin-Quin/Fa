//! Helpers for arithmetic, stops and the limits of the engine.

use crate::tree::Helper;

/// The names in the order of [`Helper`], followed by the stops and the handler
/// of the limits of the engine.
pub const NAMES: [&str; 7] = [
	"$add",
	"$subtract",
	"$multiply",
	"$negate",
	"$overflow",
	"$stop",
	"$limit",
];

pub fn name(helper: Helper) -> &'static str {
	NAMES[helper as usize]
}

/// When only arithmetic can stop, the reporting code goes directly in `$overflow`.
pub fn overflow(calls_stop: bool) -> String {
	let reason = "integer overflow: ${exact} doesn't fit in ${type}";
	if !calls_stop {
		return report("$overflow(exact, type, place)", reason);
	}
	format!(
		"function $overflow(exact, type, place) {{
	$stop(`{reason}`, place);
}}
"
	)
}

pub fn stop() -> String {
	report("$stop(reason, place)", "${reason}")
}

fn report(signature: &str, reason: &str) -> String {
	format!(
		"function {signature} {{
	console.error(`stop: {reason}\\n  at ${{place}}`);
	process.exit(101);
}}
"
	)
}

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

/// Rounding cannot bring an unsafe result back inside any supported range.
/// Only a stop needs the exact computation with `BigInt`.
pub fn text(helper: Helper, bounded: bool) -> String {
	let (operands, operation, exact) = match helper {
		Helper::Add => (
			"left, right",
			"left + right",
			"BigInt(left) + BigInt(right)",
		),
		Helper::Subtract => (
			"left, right",
			"left - right",
			"BigInt(left) - BigInt(right)",
		),
		// `+ 0` turns the `-0` of a product into the one zero of Fa.
		Helper::Multiply => (
			"left, right",
			"left * right + 0",
			"BigInt(left) * BigInt(right)",
		),
		Helper::Negate => ("value", "0 - value", "-BigInt(value)"),
	};
	// A call for `Int53` passes no bounds, so a bounded helper gives them their defaults.
	let (bounds, outside) = if bounded {
		(
			", minimum = Number.MIN_SAFE_INTEGER, maximum = Number.MAX_SAFE_INTEGER",
			"result < minimum || result > maximum",
		)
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
