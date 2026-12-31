//## $poolAdd
//# A pool is an array, where a free slot is a hole. `free` holds the free slots, once there is one.
function $poolAdd(pool, item) {
	const slot = pool.free?.pop() ?? pool.length;
	pool[slot] = item;
	return slot;
}
//## $poolTake
function $poolTake(pool, slot) {
	const item = pool[slot];
	delete pool[slot];
	(pool.free ??= []).push(slot);
	(pool.departures ??= [])[slot] = (pool.departures[slot] ?? 0) + 1;
	return item;
}
//## $poolSize
function $poolSize(pool) {
	return pool.length - (pool.free?.length ?? 0);
}
//## $poolIsLive
function $poolIsLive(pool, slot) {
	return slot in pool;
}
//## $poolDepartures
function $poolDepartures(pool, slot) {
	return pool.departures?.[slot] ?? 0;
}
//## $poolSlot
//# The items that a function received alone are often the last ones.
function $poolSlot(pool, item) {
	const slots = (pool.slots ??= new WeakMap());
	let slot = slots.get(item);
	if (slot === undefined || pool[slot] !== item) slots.set(item, (slot = pool.lastIndexOf(item)));
	return slot;
}
//## $poolCopy
function $poolCopy(pool, items) {
	if (pool.free) {
		items.free = pool.free.slice();
		items.departures = pool.departures.slice();
	}
	return items;
}
//## $poolEqual
//# Each item needs an equal one of its own. The search starts after the last one found, so pools
//# filled in the same order compare in one pass.
function $poolEqual(left, right, same) {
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
//## $filledBytes
function $filledBytes(length, value) {
	const bytes = new Uint8Array(length);
	if (value !== 0) bytes.fill(value);
	return bytes;
}
//## $sameFloat
//# The equality of two keys: NaN is the same key as itself.
function $sameFloat(left, right) {
	return left === right || left !== left && right !== right;
}
//## $table
//# `same` is the first of three comparisons of `$treeEqual`, when an integer of a key or a value can be
//# a number or a bigint: two keys, two values, then two values inside a key.
function $table(items, map, same) {
	const entries = [];
	entries.$map = map;
	entries.$same = same;
	for (const item of items) $tablePut(entries, item);
	return entries;
}
//## $arraySwap
function $arraySwap(array, left, right) {
	const saved = array[left];
	array[left] = array[right];
	array[right] = saved;
}
//## $tablePut
//# An index with more removed keys than present ones is made again by the next search. So is one
//# whose record, used as a key, is replaced by an equal one.
function $tablePut(entries, item) {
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
//## $view
//# Leave reads of an array view live and forward item writes. All view
//# bounds and the prohibition on resizing are checked before code generation.
function $view(values, start, end) {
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
//## $parent
//# Follow a returned selection up to the object that holds the selected
//# slot. Its last key stays outside, so the result can be assigned.
function $parent(owner, keys) {
	for (let i = 0; i < keys.length - 1; i++) {
		owner = typeof keys[i] === "function" ? keys[i](owner) : owner[keys[i]];
	}
	return owner;
}
//## $forward
//# Only this call recognizes the boundary. An intervening Fa catch can
//# handle its own failures without intercepting the callback's extra errors.
function $forward(invoke, positions, ...args) {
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
//## $treeCopy
//# A generated case copies a node with the types of its pair. List the nodes first, then copy
//# the children before their parents, without a stack frame per recursive child.
function $treeCopy(pair, value) {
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
//## $treeEqual
//# A generated case compares two nodes with the types of its pair. Its children wait for their
//# turn, without a stack frame per recursive child.
function $treeEqual(pair, left, right) {
	const pending = [[pair, left, right]];
	while (pending.length) {
		if (!$treeSame(...pending.pop(), (...child) => pending.push(child))) return false;
	}
	return true;
}
//## $treeText
//# A generated case produces text fragments, or deferred visits to children.
function $treeText(layout, value) {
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
//## $keyIndex
//# Most keys are a number or a text, which `===` compares. A `NaN` is the same key as another one.
//# In a long table, `$index` holds the number of each such key, given in the order of insertion.
//# A removal moves the entries and keeps their order: an entry is before its number, by at most
//# the count of removed entries. A key that left the table keeps its number until the next index.
function $keyIndex(entries, key) {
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
//## $tableEqual
//# Keys compare recursively by SameValueZero. For ordinary map equality
//# the values retain IEEE comparison, including through nested records.
//# A record of the searched key can have hidden fields, unlike the key of the table on the left.
function $tableEqual(left, right, key = false) {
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
//## $drain
function $drain(destroy, value) {
	const pending = [destroy, value];
	while (pending.length) {
		const item = pending.pop();
		const visit = pending.pop();
		visit(item, pending);
	}
}
//## $equalBytes
function $equalBytes(left, right) {
	return left.length === right.length && left.every((value, index) => value === right[index]);
}
//## $bytesText
function $bytesText(bytes) {
	return "[" + bytes.join(", ") + "]";
}
//## $encodeUtf8
function $encodeUtf8(text) {
	$encodeUtf8.codec ??= new TextEncoder();
	return $encodeUtf8.codec.encode(text);
}
//## $decodeUtf8Lossy
function $decodeUtf8Lossy(bytes) {
	$decodeUtf8Lossy.codec ??= new TextDecoder("utf-8", {ignoreBOM: true});
	return $decodeUtf8Lossy.codec.decode(bytes);
}
//## $decodeUtf8
//# TextDecoder does not give a byte offset. Scan only on failure, returning
//# the leading byte of the first malformed or truncated sequence.
function $decodeUtf8(bytes) {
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
//## $utf8Length
function $utf8Length(text) {
	let length = 0;
	for (const unit of text) {
		const point = unit.codePointAt(0);
		length += point < 128 ? 1 : point < 2048 ? 2 : point < 65536 ? 3 : 4;
	}
	return length;
}
//## $replacement
function $replacement(value) {
	return () => value;
}
//## $limit
function $limit(error) {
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
//## $Failure
//# A failure holds the error, a value of the program. It does not extend `Error`, so throwing it
//# captures no stack. It is a function and not a `class`: a function declaration is hoisted, so
//# the top level may throw before the line that declares it, where a class would not exist yet.
function $Failure(value) {
	this.value = value;
}
//## $floorDivide
//# The floor quotient of two floats, computed from the remainder as `$floorRemainder` computes it,
//# so that the quotient times the divisor plus the remainder gives the dividend back within
//# rounding. `Math.floor(left / right)` would not: `1 / 0.1` rounds up to 10, while 0.1 goes 9
//# times into 1. The last test rounds a quotient left a hair beside its integer. The integer
//# quotient stays an inline `Math.floor(left / right) + 0`, exact for integers only.
function $floorDivide(left, right) {
	const remainder = left % right;
	let quotient = (left - remainder) / right;
	if (remainder !== 0 && (remainder < 0) !== (right < 0)) {
		quotient -= 1;
	}
	const floor = Math.floor(quotient);
	return quotient - floor > 0.5 ? floor + 1 : floor;
}
//## $floorRemainder
//# JavaScript gives the remainder the sign of the dividend. Adding the divisor
//# only for opposite signs keeps the sum safe. Adding zero removes negative zero.
function $floorRemainder(left, right) {
	const remainder = left % right;
	if (remainder !== 0 && (remainder < 0) !== (right < 0)) {
		return remainder + right;
	}
	return remainder + 0;
}
//## $power
//# Squaring uses only integer multiplications. Once a product is unsafe, the final
//# result is unsafe too. Halving by division keeps all 53 bits of the exponent.
function $power(base, exponent) {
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
//## $quote
function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
//## $float32Text
//# The first of the roundings to 1, 2, … 9 significant digits that reads back as the same Float32,
//# printed as that number prints. `toPrecision` rounds the exact value, ties away from zero, and
//# 9 digits always read back, NaN aside.
function $float32Text(value) {
	let digits = 1;
	while (digits < 9 && Math.fround(Number(value.toPrecision(digits))) !== value) {
		digits += 1;
	}
	return String(Number(value.toPrecision(digits)));
}
//## $percentageText
function $percentageText(value) {
	return String(Number((value * 100).toPrecision(15))) + "%";
}
//## $round
//# To the nearest integer, a half away from zero. `Math.round` rounds a half up, so a negative value
//# is rounded as its opposite; the sign of zero and NaN go through.
function $round(value) {
	return value < 0 ? -Math.round(-value) : Math.round(value);
}
//## $bigDivide
//# BigInt division truncates toward zero. Adjust both operations when a
//# nonzero remainder would have the wrong sign.
function $bigDivide(left, right) {
	const quotient = left / right;
	return left % right !== 0n && (left < 0n) !== (right < 0n) ? quotient - 1n : quotient;
}
//## $bigRemainder
function $bigRemainder(left, right) {
	const remainder = left % right;
	return remainder !== 0n && (left < 0n) !== (right < 0n) ? remainder + right : remainder;
}
//## $bigPower
function $bigPower(left, right) {
	return left ** right;
}
//## $checkedBigPower
function $checkedBigPower(left, right, type, place, minimum, maximum) {
	const result = left ** (right < 128n ? right : 128n + right % 2n);
	if (result < minimum || result > maximum) {
		const exact = BigInt.asIntN(128, result) === result || BigInt.asUintN(128, result) === result;
		$overflow(exact ? result : `${left} ** ${right}`, type, place);
	}
	return result;
}
//## $wrap
//# Subtracting the minimum also handles a range that does not contain zero.
function $wrap(value, minimum, maximum) {
	const width = maximum - minimum + 1n;
	return minimum + ((value - minimum) % width + width) % width;
}
//## $saturate
function $saturate(value, minimum, maximum) {
	return value < minimum ? minimum : value > maximum ? maximum : value;
}
//## $boundedPower
//# Beyond 128 only the sign, zero and ±1 can affect a clamp or an optional result.
function $boundedPower(base, exponent) {
	return base ** (exponent < 128n ? exponent : 128n + exponent % 2n);
}
//## $tryInteger
function $tryInteger(value, minimum, maximum) {
	return value < minimum || value > maximum ? undefined : value;
}
//## $wrapPower
//# Reduce each product before squaring again, including for very large exponents.
function $wrapPower(base, exponent, width) {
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
//## $integer
//# Finite numbers can flow through unbounded Integer stores even beyond
//# Int53. A proof or a different destination can require a narrower range.
function $integer(value, minimum = -Infinity, maximum = Infinity) {
	if (typeof value === "number" && (!Number.isFinite(value) || value < minimum || value > maximum)) {
		console.error("stop: Integer outside the proven range");
		process.exit(101);
	}
	return value;
}
//## $roundedBigPower
//# Preserve the parity of the exponent when converting a BigInt to a number.
//# For exponents >= 1024 only 0 and ±1 can give finite results.
function $roundedBigPower(base, exponent) {
	return $power(Number(base), Number(exponent < 1024n ? exponent : 1024n + exponent % 2n));
}
//## $position
function $position(index) {
	return index < 0 ? undefined : index;
}
//## $parseInteger
//# JavaScript's Number and BigInt also accept whitespace, empty strings
//# and radix prefixes. Parse only the complete decimal grammar of the IR.
function $parseInteger(text) {
	return /^[+-]?[0-9]+$/.test(text) ? BigInt(text) : undefined;
}
//## $parseFloat
function $parseFloat(text) {
	return /^(?:[+-]?(?:Infinity|(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?)|NaN)$/.test(text) ? Number(text) : undefined;
}
//## $toNumber
//# A store or comparison may have a union on either side. Preserve its other alternatives.
function $toNumber(value) {
	return typeof value === "bigint" ? Number(value) : value;
}
//## $toBigInt
function $toBigInt(value) {
	return typeof value === "number" ? BigInt(value) : value;
}
//## $flagUnion
//# JavaScript bit operations on numbers give signed 32-bit results. The top
//# bit of a 32-flag set has weight 2^31, including after a union or removal.
function $flagUnion(left, right) {
	const bits = left | right;
	return typeof bits === "number" ? bits >>> 0 : bits;
}
//## $flagDifference
function $flagDifference(left, right) {
	const bits = left & ~right;
	return typeof bits === "number" ? bits >>> 0 : bits;
}
//## $flagSubset
function $flagSubset(left, right) {
	return !(left & ~right);
}
//## $flagNames
function $flagNames(bits, paths) {
	return paths.filter((_, bit) => typeof bits === "number" ? bits & (1 << bit) : bits & (1n << BigInt(bit)));
}
//## $flagText
function $flagText(names) {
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
