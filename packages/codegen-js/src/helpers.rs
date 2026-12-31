//! Helpers for arithmetic, quoted strings, stops and the limits of the engine.

use crate::tree::Helper;

/// The class of the failures, and the exception a handler catches.
pub const FAILURE: &str = "$Failure";
pub const CAUGHT: &str = "$caught";

/// The names in the order of [`Helper`], followed by the stops, the handler of the limits of the
/// engine and the names of failures.
pub const NAMES: [&str; 71] = [
	"$add",
	"$subtract",
	"$multiply",
	"$negate",
	"$floorDivide",
	"$floorRemainder",
	"$power",
	"$check",
	"$checkedPower",
	"$quote",
	"$float32Text",
	"$percentageText",
	"$flagUnion",
	"$flagDifference",
	"$flagSubset",
	"$flagNames",
	"$flagText",
	"$round",
	"$bigDivide",
	"$bigRemainder",
	"$bigPower",
	"$checkedBigPower",
	"$toNumber",
	"$toBigInt",
	"$wrap",
	"$wrapAdd",
	"$wrapSubtract",
	"$wrapMultiply",
	"$wrapPower",
	"$integer",
	"$roundedBigPower",
	"$saturate",
	"$boundedPower",
	"$tryInteger",
	"$parseInteger",
	"$parseFloat",
	"$position",
	"$utf8Length",
	"$replacement",
	"$filledBytes",
	"$equalBytes",
	"$sameFloat",
	"$table",
	"$tablePut",
	"$arraySwap",
	"$tableEqual",
	"$drain",
	"$treeCopy",
	"$treeEqual",
	"$treeText",
	"$parent",
	"$forward",
	"$keyIndex",
	"$view",
	"$bytesText",
	"$encodeUtf8",
	"$decodeUtf8",
	"$decodeUtf8Lossy",
	"$poolAdd",
	"$poolTake",
	"$poolSize",
	"$poolIsLive",
	"$poolDepartures",
	"$poolSlot",
	"$poolCopy",
	"$poolEqual",
	"$overflow",
	"$stop",
	"$limit",
	FAILURE,
	CAUGHT,
];

pub fn name(helper: Helper) -> &'static str {
	NAMES[helper as usize]
}

/// When only arithmetic can stop, the reporting code goes directly in `$overflow`.
pub fn overflow(calls_stop: bool) -> String {
	let reason = "integer overflow: ${exact} doesn't fit in ${type}";
	if !calls_stop {
		return report("$overflow(exact, type, place)", reason, "101");
	}
	format!(
		"function $overflow(exact, type, place) {{
	$stop(`{reason}`, place);
}}
"
	)
}

pub fn stop(testing: bool) -> String {
	if testing {
		report("$stop(reason, place, status = 101)", "${reason}", "status")
	} else {
		report("$stop(reason, place)", "${reason}", "101")
	}
}

fn report(signature: &str, reason: &str, status: &str) -> String {
	format!(
		"function {signature} {{
	console.error(`stop: {reason}\\n  at ${{place}}`);
	process.exit({status});
}}
"
	)
}

// A pool is an array, where a free slot is a hole. `free` holds the free slots, once there is one.
const POOL_ADD: &str = r#"function $poolAdd(pool, item) {
	const slot = pool.free?.pop() ?? pool.length;
	pool[slot] = item;
	return slot;
}
"#;

const POOL_TAKE: &str = r#"function $poolTake(pool, slot) {
	const item = pool[slot];
	delete pool[slot];
	(pool.free ??= []).push(slot);
	(pool.departures ??= [])[slot] = (pool.departures[slot] ?? 0) + 1;
	return item;
}
"#;

const POOL_SIZE: &str = r#"function $poolSize(pool) {
	return pool.length - (pool.free?.length ?? 0);
}
"#;

const POOL_IS_LIVE: &str = r#"function $poolIsLive(pool, slot) {
	return slot in pool;
}
"#;

const POOL_DEPARTURES: &str = r#"function $poolDepartures(pool, slot) {
	return pool.departures?.[slot] ?? 0;
}
"#;

// The items that a function received alone are often the last ones.
const POOL_SLOT: &str = r#"function $poolSlot(pool, item) {
	const slots = (pool.slots ??= new WeakMap());
	let slot = slots.get(item);
	if (slot === undefined || pool[slot] !== item) slots.set(item, (slot = pool.lastIndexOf(item)));
	return slot;
}
"#;

const POOL_COPY: &str = r#"function $poolCopy(pool, items) {
	if (pool.free) {
		items.free = pool.free.slice();
		items.departures = pool.departures.slice();
	}
	return items;
}
"#;

// Each item needs an equal one of its own. The search starts after the last one found, so pools
// filled in the same order compare in one pass.
const POOL_EQUAL: &str = r#"function $poolEqual(left, right, same) {
	const others = right.filter(() => true);
	const items = left.filter(() => true);
	return items.length === others.length && items.every((item, position) => {
		let found = position;
		while (found < others.length && !same(item, others[found])) found++;
		if (found === others.length) return false;
		if (found > position) others.splice(position, 0, ...others.splice(found, 1));
		return true;
	});
}
"#;

const FILLED_BYTES: &str = r#"function $filledBytes(length, value) {
	const bytes = new Uint8Array(length);
	if (value !== 0) bytes.fill(value);
	return bytes;
}
"#;

/// The equality of two keys: NaN is the same key as itself.
const SAME_FLOAT: &str = r#"function $sameFloat(left, right) {
	return left === right || left !== left && right !== right;
}
"#;

// `same` is the first of three comparisons of `$treeEqual`, when an integer of a key or a value can be
// a number or a bigint: two keys, two values, then two values inside a key.
const TABLE: &str = r#"function $table(items, map, same) {
	const entries = [];
	entries.$map = map;
	entries.$same = same;
	for (const item of items) $tablePut(entries, item);
	return entries;
}
"#;

const ARRAY_SWAP: &str = r#"function $arraySwap(array, left, right) {
	const saved = array[left];
	array[left] = array[right];
	array[right] = saved;
}
"#;

// An index with more removed keys than present ones is made again by the next search. So is one
// whose record, used as a key, is replaced by an equal one.
const TABLE_PUT: &str = r#"function $tablePut(entries, item) {
	const key = entries.$map ? item[0] : item;
	const position = $keyIndex(entries, key);
	const index = entries.$index;
	if (position < 0) {
		entries.push(item);
		index?.set(key, index.next++);
		if (index?.size > 2 * entries.length) entries.$index = undefined;
	} else if (entries.$map) {
		entries[position] = item;
		if (typeof key === "object") entries.$index = undefined;
	}
	return position < 0;
}
"#;

// Leave reads of an array view live and forward item writes. All view
// bounds and the prohibition on resizing are checked before code generation.
const VIEW: &str = r#"function $view(values, start, end) {
	if (typeof values === "string") return values.slice(start, end);
	if (ArrayBuffer.isView(values)) return values.subarray(start, end);
	const index = key => typeof key === "string" && /^(0|[1-9][0-9]*)$/.test(key) && +key < end - start;
	return new Proxy(Array(end - start), {
		get: (items, key) => index(key) ? values[start + +key] : items[key],
		has: (items, key) => index(key) || key in items,
		set: (items, key, value) => {
			if (!index(key)) return false;
			values[start + +key] = value;
			return true;
		}
	});
}
"#;

// Follow a returned selection up to the object that holds the selected
// slot. Its last key stays outside, so the result can be assigned.
const PARENT: &str = r#"function $parent(owner, keys) {
	for (let i = 0; i < keys.length - 1; i++) {
		owner = typeof keys[i] === "function" ? keys[i](owner) : owner[keys[i]];
	}
	return owner;
}
"#;

// Only this call recognizes the boundary. An intervening Fa catch can
// handle its own failures without intercepting the callback's extra errors.
const FORWARD: &str = r#"function $forward(invoke, positions, ...args) {
	const boundary = {};
	for (const i of positions) {
		const callback = args[i];
		args[i] = (...values) => {
			try {
				return callback(...values);
			} catch (error) {
				if (error instanceof $Failure) throw { boundary, error };
				throw error;
			}
		};
	}
	try {
		return invoke(...args);
	} catch (failure) {
		if (failure?.boundary === boundary) throw failure.error;
		throw failure;
	}
}
"#;

// A generated case copies a node with the types of its pair. List the nodes first, then copy
// the children before their parents, without a stack frame per recursive child.
const TREE_COPY: &str = r#"function $treeCopy(pair, value) {
	const root = { pair, value, children: [] };
	const nodes = [root];
	for (const node of nodes) {
		$treeNode(node.pair, node.value, (pair, value) => {
			const child = { pair, value, children: [] };
			node.children.push(child);
			nodes.push(child);
		});
	}
	for (const node of nodes.reverse()) {
		let next = 0;
		node.copy = $treeNode(node.pair, node.value, () => node.children[next++].copy);
	}
	return root.copy;
}
"#;

// A generated case compares two nodes with the types of its pair. Its children wait for their
// turn, without a stack frame per recursive child.
const TREE_EQUAL: &str = r#"function $treeEqual(pair, left, right) {
	const pending = [[pair, left, right]];
	while (pending.length) {
		if (!$treeSame(...pending.pop(), (...child) => pending.push(child))) return false;
	}
	return true;
}
"#;

// A generated case produces text fragments, or deferred visits to children.
const TREE_TEXT: &str = r#"function $treeText(layout, value) {
	const pending = [{ layout, value }];
	const parts = [];
	while (pending.length) {
		const part = pending.pop();
		if (Array.isArray(part)) {
			for (let i = part.length - 1; i >= 0; i--) pending.push(part[i]);
		} else if (part != null && typeof part === "object") {
			pending.push($treeParts(part.layout, part.value));
		} else {
			parts.push(String(part));
		}
	}
	return parts.join("");
}
"#;

// Most keys are a number or a text, which `===` compares. A `NaN` is the same key as another one.
// In a long table, `$index` holds the number of each such key, given in the order of insertion.
// A removal moves the entries and keeps their order: an entry is before its number, by at most
// the count of removed entries. A key that left the table keeps its number until the next index.
const KEY_INDEX: &str = r#"function $keyIndex(entries, key) {
	const { $same } = entries;
	if (typeof key === "object" || $same !== undefined || key !== key) {
		return entries.findIndex(item => {
			const own = entries.$map ? item[0] : item;
			return $same === undefined ? $tableEqual(own, key, true) : $treeEqual($same, own, key);
		});
	}
	if (entries.length < 16) {
		for (let position = 0; position < entries.length; position++) {
			if ((entries.$map ? entries[position][0] : entries[position]) === key) return position;
		}
		return -1;
	}
	let index = entries.$index;
	if (!index) {
		index = entries.$index = new Map(entries.map((item, number) => [entries.$map ? item[0] : item, number]));
		index.next = entries.length;
	}
	const number = index.get(key);
	if (number === undefined) return -1;
	let low = Math.max(number - index.next + entries.length, 0);
	let high = Math.min(number, entries.length - 1);
	while (low < high) {
		const middle = (low + high) >>> 1;
		if (index.get(entries.$map ? entries[middle][0] : entries[middle]) < number) low = middle + 1;
		else high = middle;
	}
	return (entries.$map ? entries[low][0] : entries[low]) === key ? low : -1;
}
"#;

// Keys compare recursively by SameValueZero. For ordinary map equality
// the values retain IEEE comparison, including through nested records.
// A record of the searched key can have hidden fields, unlike the key of the table on the left.
const TABLE_EQUAL: &str = r#"function $tableEqual(left, right, key = false) {
	const pending = [[left, right]];
	const visible = field => !field.startsWith('#');
	while (pending.length) {
		const [a, b] = pending.pop();
		if (a == null || b == null || typeof a !== "object" || typeof b !== "object") {
			if (a !== b && !(key && Number.isNaN(a) && Number.isNaN(b))) return false;
			continue;
		}
		if (Array.isArray(a) !== Array.isArray(b) || ArrayBuffer.isView(a) !== ArrayBuffer.isView(b)) return false;
		if (a.$map !== b.$map) return false;
		if (a.$map !== undefined) {
			if (a.length !== b.length) return false;
			for (const item of a) {
				const index = $keyIndex(b, a.$map ? item[0] : item);
				if (index < 0) return false;
				if (!a.$map) continue;
				if (a.$same === undefined) pending.push([item[1], b[index][1]]);
				else if (!$treeEqual(a.$same + (key ? 2 : 1), item[1], b[index][1])) return false;
			}
			continue;
		}
		const fields = Object.keys(a).filter(visible);
		const list = Array.isArray(a) || ArrayBuffer.isView(a);
		if ((list || !key) && fields.length !== Object.keys(b).filter(visible).length) return false;
		for (const field of fields) {
			if (!Object.hasOwn(b, field)) return false;
			pending.push([a[field], b[field]]);
		}
	}
	return true;
}
"#;

const EQUAL_BYTES: &str = r#"function $equalBytes(left, right) {
	return left.length === right.length && left.every((value, index) => value === right[index]);
}
"#;

const BYTES_TEXT: &str = r#"function $bytesText(bytes) {
	return "[" + bytes.join(", ") + "]";
}
"#;

const ENCODE_UTF8: &str = r#"function $encodeUtf8(text) {
	$encodeUtf8.codec ??= new TextEncoder();
	return $encodeUtf8.codec.encode(text);
}
"#;

const DECODE_UTF8_LOSSY: &str = r#"function $decodeUtf8Lossy(bytes) {
	$decodeUtf8Lossy.codec ??= new TextDecoder("utf-8", {ignoreBOM: true});
	return $decodeUtf8Lossy.codec.decode(bytes);
}
"#;

// TextDecoder does not give a byte offset. Scan only on failure, returning
// the leading byte of the first malformed or truncated sequence.
const DECODE_UTF8: &str = r#"function $decodeUtf8(bytes) {
	$decodeUtf8.codec ??= new TextDecoder("utf-8", {fatal: true, ignoreBOM: true});
	try {
		return $decodeUtf8.codec.decode(bytes);
	} catch (error) {
		if (!(error instanceof TypeError)) throw error;
		for (let index = 0; index < bytes.length;) {
			const start = index;
			const first = bytes[index++];
			if (first < 0x80) continue;
			if (first < 0xc2 || first > 0xf4) return start;
			const count = first < 0xe0 ? 1 : first < 0xf0 ? 2 : 3;
			if (index + count > bytes.length) return start;
			let min = first === 0xe0 ? 0xa0 : first === 0xf0 ? 0x90 : 0x80;
			let max = first === 0xed ? 0x9f : first === 0xf4 ? 0x8f : 0xbf;
			for (let n = 0; n < count; n++) {
				const next = bytes[index++];
				if (next < min || next > max) return start;
				min = 0x80;
				max = 0xbf;
			}
		}
		throw error;
	}
}
"#;

const UTF8_LENGTH: &str = r#"function $utf8Length(text) {
	let length = 0;
	for (const unit of text) {
		const point = unit.codePointAt(0);
		length += point < 128 ? 1 : point < 2048 ? 2 : point < 65536 ? 3 : 4;
	}
	return length;
}
"#;

const REPLACEMENT: &str = r#"function $replacement(value) {
	return () => value;
}
"#;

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
		case "Out of memory: BigInt generated from this operation is too big":
		case "Maximum BigInt size exceeded":
		case "Invalid string length":
			console.error("stop: out of memory");
			break;
		default:
			throw error;
	}
	process.exit(101);
}
"#;

/// A failure holds the error, a value of the program. It does not extend `Error`, so throwing it
/// captures no stack. It is a function and not a `class`: a function declaration is hoisted, so
/// the top level may throw before the line that declares it, where a class would not exist yet.
pub const FAILURE_CLASS: &str = "function $Failure(value) {
	this.value = value;
}
";

// The floor quotient of two floats, computed from the remainder as `$floorRemainder` computes it,
// so that the quotient times the divisor plus the remainder gives the dividend back within
// rounding. `Math.floor(left / right)` would not: `1 / 0.1` rounds up to 10, while 0.1 goes 9
// times into 1. The last test rounds a quotient left a hair beside its integer. The integer
// quotient stays an inline `Math.floor(left / right) + 0`, exact for integers only.
const FLOOR_DIVIDE: &str = "function $floorDivide(left, right) {
	const remainder = left % right;
	let quotient = (left - remainder) / right;
	if (remainder !== 0 && (remainder < 0) !== (right < 0)) {
		quotient -= 1;
	}
	const floor = Math.floor(quotient);
	return quotient - floor > 0.5 ? floor + 1 : floor;
}
";

// JavaScript gives the remainder the sign of the dividend. Adding the divisor
// only for opposite signs keeps the sum safe. Adding zero removes negative zero.
const FLOOR_REMAINDER: &str = "function $floorRemainder(left, right) {
	const remainder = left % right;
	if (remainder !== 0 && (remainder < 0) !== (right < 0)) {
		return remainder + right;
	}
	return remainder + 0;
}
";

// Squaring uses only integer multiplications. Once a product is unsafe, the final
// result is unsafe too. Halving by division keeps all 53 bits of the exponent.
const POWER: &str = "function $power(base, exponent) {
	let result = 1;
	while (exponent > 0) {
		if (exponent % 2 === 1) {
			result *= base;
		}
		exponent = Math.floor(exponent / 2);
		base *= base;
	}
	return result;
}
";

const QUOTE: &str = r#"function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
"#;

// The first of the roundings to 1, 2, … 9 significant digits that reads back as the same Float32,
// printed as that number prints. `toPrecision` rounds the exact value, ties away from zero, and
// 9 digits always read back, NaN aside.
const FLOAT32_TEXT: &str = "function $float32Text(value) {
	let digits = 1;
	while (digits < 9 && Math.fround(Number(value.toPrecision(digits))) !== value) {
		digits += 1;
	}
	return String(Number(value.toPrecision(digits)));
}
";

const PERCENTAGE_TEXT: &str = r#"function $percentageText(value) {
	return String(Number((value * 100).toPrecision(15))) + "%";
}
"#;

// To the nearest integer, a half away from zero. `Math.round` rounds a half up, so a negative value
// is rounded as its opposite; the sign of zero and NaN go through.
const ROUND: &str = "function $round(value) {
	return value < 0 ? -Math.round(-value) : Math.round(value);
}
";

// BigInt division truncates toward zero. Adjust both operations when a
// nonzero remainder would have the wrong sign.
const BIG_DIVIDE: &str = "function $bigDivide(left, right) {
	const quotient = left / right;
	return left % right !== 0n && (left < 0n) !== (right < 0n) ? quotient - 1n : quotient;
}
";

const BIG_REMAINDER: &str = "function $bigRemainder(left, right) {
	const remainder = left % right;
	return remainder !== 0n && (left < 0n) !== (right < 0n) ? remainder + right : remainder;
}
";

const BIG_POWER: &str = "function $bigPower(left, right) {
	return left ** right;
}
";

const CHECKED_BIG_POWER: &str =
	"function $checkedBigPower(left, right, type, place, minimum, maximum) {
	const result = left ** (right < 128n ? right : 128n + right % 2n);
	if (result < minimum || result > maximum) {
		const exact = BigInt.asIntN(128, result) === result || BigInt.asUintN(128, result) === result;
		$overflow(exact ? result : `${left} ** ${right}`, type, place);
	}
	return result;
}
";

// Subtracting the minimum also handles a range that does not contain zero.
const WRAP: &str = "function $wrap(value, minimum, maximum) {
	const width = maximum - minimum + 1n;
	return minimum + ((value - minimum) % width + width) % width;
}
";

const SATURATE: &str = "function $saturate(value, minimum, maximum) {
	return value < minimum ? minimum : value > maximum ? maximum : value;
}
";

// Beyond 128 only the sign, zero and ±1 can affect a clamp or an optional result.
const BOUNDED_POWER: &str = "function $boundedPower(base, exponent) {
	return base ** (exponent < 128n ? exponent : 128n + exponent % 2n);
}
";

const TRY_INTEGER: &str = "function $tryInteger(value, minimum, maximum) {
	return value < minimum || value > maximum ? undefined : value;
}
";

// Reduce each product before squaring again, including for very large exponents.
const WRAP_POWER: &str = "function $wrapPower(base, exponent, width) {
	let result = 1n;
	base %= width;
	while (exponent > 0n) {
		if (exponent % 2n === 1n) {
			result = result * base % width;
		}
		exponent /= 2n;
		base = base * base % width;
	}
	return result;
}
";

// Finite numbers can flow through unbounded Integer stores even beyond
// Int53. A proof or a different destination can require a narrower range.
const INTEGER: &str = r#"function $integer(value, minimum = -Infinity, maximum = Infinity) {
	if (typeof value === "number" && (!Number.isFinite(value) || value < minimum || value > maximum)) {
		console.error("stop: Integer outside the proven range");
		process.exit(101);
	}
	return value;
}
"#;

// Preserve the parity of the exponent when converting a BigInt to a number.
// For exponents >= 1024 only 0 and ±1 can give finite results.
const ROUNDED_BIG_POWER: &str = "function $roundedBigPower(base, exponent) {
	return $power(Number(base), Number(exponent < 1024n ? exponent : 1024n + exponent % 2n));
}
";

const POSITION: &str = r"function $position(index) {
	return index < 0 ? undefined : index;
}
";

// JavaScript's Number and BigInt also accept whitespace, empty strings
// and radix prefixes. Parse only the complete decimal grammar of the IR.
const PARSE_INTEGER: &str = r"function $parseInteger(text) {
	return /^[+-]?[0-9]+$/.test(text) ? BigInt(text) : undefined;
}
";

const PARSE_FLOAT: &str = r"function $parseFloat(text) {
	return /^(?:[+-]?(?:Infinity|(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?)|NaN)$/.test(text) ? Number(text) : undefined;
}
";

// A store or comparison may have a union on either side. Preserve its other alternatives.
const TO_NUMBER: &str = r#"function $toNumber(value) {
	return typeof value === "bigint" ? Number(value) : value;
}
"#;

const TO_BIG_INT: &str = r#"function $toBigInt(value) {
	return typeof value === "number" ? BigInt(value) : value;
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
		Helper::FloorDivide => return FLOOR_DIVIDE.to_string(),
		Helper::FloorRemainder => return FLOOR_REMAINDER.to_string(),
		Helper::Power => return POWER.to_string(),
		Helper::Quote => return QUOTE.to_string(),
		Helper::Float32Text => return FLOAT32_TEXT.to_string(),
		Helper::PercentageText => return PERCENTAGE_TEXT.to_string(),
		Helper::FlagUnion => return FLAG_UNION.to_string(),
		Helper::FlagDifference => return FLAG_DIFFERENCE.to_string(),
		Helper::FlagSubset => return FLAG_SUBSET.to_string(),
		Helper::FlagNames => return FLAG_NAMES.to_string(),
		Helper::FlagText => return FLAG_TEXT.to_string(),
		Helper::Round => return ROUND.to_string(),
		Helper::BigDivide => return BIG_DIVIDE.to_string(),
		Helper::BigRemainder => return BIG_REMAINDER.to_string(),
		Helper::BigPower => return BIG_POWER.to_string(),
		Helper::CheckedBigPower => return CHECKED_BIG_POWER.to_string(),
		Helper::ToNumber => return TO_NUMBER.to_string(),
		Helper::ToBigInt => return TO_BIG_INT.to_string(),
		Helper::Wrap => return WRAP.to_string(),
		Helper::WrapAdd => return wrapped(helper, "left + right"),
		Helper::WrapSubtract => return wrapped(helper, "left - right"),
		Helper::WrapMultiply => return wrapped(helper, "left * right"),
		Helper::Saturate => return SATURATE.to_string(),
		Helper::BoundedPower => return BOUNDED_POWER.to_string(),
		Helper::TryInteger => return TRY_INTEGER.to_string(),
		Helper::WrapPower => return WRAP_POWER.to_string(),
		Helper::Integer => return INTEGER.to_string(),
		Helper::RoundedBigPower => return ROUNDED_BIG_POWER.to_string(),
		Helper::ParseInteger => return PARSE_INTEGER.to_string(),
		Helper::ParseFloat => return PARSE_FLOAT.to_string(),
		Helper::Position => return POSITION.to_string(),
		Helper::Utf8Length => return UTF8_LENGTH.to_string(),
		Helper::Replacement => return REPLACEMENT.to_string(),
		Helper::FilledBytes => return FILLED_BYTES.to_string(),
		Helper::SameFloat => return SAME_FLOAT.to_string(),
		Helper::Table => return TABLE.to_string(),
		Helper::TablePut => return TABLE_PUT.to_string(),
		Helper::ArraySwap => return ARRAY_SWAP.to_string(),
		Helper::TableEqual => return TABLE_EQUAL.to_string(),
		Helper::Drain => {
			return r#"function $drain(destroy, value) {
	const pending = [destroy, value];
	while (pending.length) {
		const item = pending.pop();
		const visit = pending.pop();
		visit(item, pending);
	}
}
"#
			.to_string();
		}
		Helper::TreeCopy => return TREE_COPY.to_string(),
		Helper::TreeEqual => return TREE_EQUAL.to_string(),
		Helper::Parent => return PARENT.to_string(),
		Helper::TreeText => return TREE_TEXT.to_string(),
		Helper::Forward => return FORWARD.to_string(),
		Helper::KeyIndex => return KEY_INDEX.to_string(),
		Helper::View => return VIEW.to_string(),
		Helper::PoolAdd => return POOL_ADD.to_string(),
		Helper::PoolTake => return POOL_TAKE.to_string(),
		Helper::PoolSize => return POOL_SIZE.to_string(),
		Helper::PoolIsLive => return POOL_IS_LIVE.to_string(),
		Helper::PoolDepartures => return POOL_DEPARTURES.to_string(),
		Helper::PoolSlot => return POOL_SLOT.to_string(),
		Helper::PoolCopy => return POOL_COPY.to_string(),
		Helper::PoolEqual => return POOL_EQUAL.to_string(),
		Helper::EqualBytes => return EQUAL_BYTES.to_string(),
		Helper::BytesText => return BYTES_TEXT.to_string(),
		Helper::EncodeUtf8 => return ENCODE_UTF8.to_string(),
		Helper::DecodeUtf8 => return DECODE_UTF8.to_string(),
		Helper::DecodeUtf8Lossy => return DECODE_UTF8_LOSSY.to_string(),
		Helper::Check => ("result", "", "result"),
		Helper::CheckedPower => ("left, right", "$power(left, right)", "exact"),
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
	let computation = if operation.is_empty() {
		String::new()
	} else {
		format!("\n\tconst result = {operation};")
	};
	// Bound the diagnostic computation too. From 128 on only 0 and ±1
	// can fit in i128, and their powers depend only on parity.
	let detail = if helper == Helper::CheckedPower {
		"const exponent = Math.min(right, 128 + right % 2);
		const power = BigInt(left) ** BigInt(exponent);
		const exact = BigInt.asIntN(128, power) === power || BigInt.asUintN(128, power) === power ? power : `${left} ** ${right}`;\n\t\t"
	} else {
		""
	};
	let name = name(helper);
	format!(
		"function {name}({operands}, type, place{bounds}) {{{computation}
	if ({outside}) {{
		{detail}$overflow({exact}, type, place);
	}}
	return result;
}}
"
	)
}

/// Rounding cannot bring a result back inside the range, so only one outside it needs the exact
/// computation. `+ 0` turns `-0` into the one zero of Fa.
fn wrapped(helper: Helper, operation: &str) -> String {
	let name = name(helper);
	let exact = operation.replace("left", "BigInt(left)");
	let exact = exact.replace("right", "BigInt(right)");
	format!(
		"function {name}(left, right, minimum, maximum) {{
	const result = {operation} + 0;
	if (result >= minimum && result <= maximum) {{
		return result;
	}}
	const start = BigInt(minimum);
	const width = BigInt(maximum) - start + 1n;
	return Number(start + (({exact} - start) % width + width) % width);
}}
"
	)
}

// JavaScript bit operations on numbers give signed 32-bit results. The top
// bit of a 32-flag set has weight 2^31, including after a union or removal.
const FLAG_UNION: &str = r#"function $flagUnion(left, right) {
	const bits = left | right;
	return typeof bits === "number" ? bits >>> 0 : bits;
}
"#;

const FLAG_DIFFERENCE: &str = r#"function $flagDifference(left, right) {
	const bits = left & ~right;
	return typeof bits === "number" ? bits >>> 0 : bits;
}
"#;

const FLAG_SUBSET: &str = r#"function $flagSubset(left, right) {
	return !(left & ~right);
}
"#;

const FLAG_NAMES: &str = r#"function $flagNames(bits, paths) {
	return paths.filter((_, bit) => typeof bits === "number" ? bits & (1 << bit) : bits & (1n << BigInt(bit)));
}
"#;

const FLAG_TEXT: &str = r#"function $flagText(names) {
	if (names.length === 0) return "{}";
	let text = "{ ";
	let previous = [];
	for (const name of names) {
		const path = name.split(".");
		let shared = 0;
		while (shared < previous.length && previous[shared] === path[shared]) shared++;
		if (previous.length) text += " }".repeat(previous.length - shared - 1) + ", ";
		text += path.slice(shared).join(" { ");
		previous = path;
	}
	return text + " }".repeat(previous.length);
}
"#;
