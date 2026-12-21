const x = 2;
const other = 5;
const all = $flagUnion(x, other);
const found = $flagSubset(x, all);
const absent = $flagSubset(x, other);
console.log($flagText($flagNames(all, ["a", "nested.x", "nested.y"])), found, absent);
const some = $flagDifference(all, x);
const names = $flagNames(some, ["a", "nested.x", "nested.y"]);
const bits = some;
console.log(`[${names.map(item => $quote(item)).join(", ")}] ${bits}`);
const small = 2147483648;
const wide = 4294967296n;
const first = BigInt(small);
const second = Number(wide);
console.log(String(first), second);

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}

function $flagUnion(left, right) {
	const bits = left | right;
	return typeof bits === "number" ? bits >>> 0 : bits;
}

function $flagDifference(left, right) {
	const bits = left & ~right;
	return typeof bits === "number" ? bits >>> 0 : bits;
}

function $flagSubset(left, right) {
	return !(left & ~right);
}

function $flagNames(bits, paths) {
	return paths.filter((_, bit) => typeof bits === "number" ? bits & (1 << bit) : bits & (1n << BigInt(bit)));
}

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
