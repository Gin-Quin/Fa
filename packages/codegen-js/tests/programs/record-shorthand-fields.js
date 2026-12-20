const inner = {x: 1};
const name = "first";
const whole = {inner, name};
console.log(`{ inner = { x = ${whole.inner.x} }, name = ${$quote(whole.name)} }`);
const label = "next";
const $1 = {inner, name: "second", count: $add(inner.x, 2, "Integer", "records.fa:6:2"), label};
console.log(`{ inner = { x = ${$1.inner.x} }, name = ${$quote($1.name)}, count = ${$1.count}, label = ${$quote($1.label)} }`);

function $add(left, right, type, place) {
	const result = left + right;
	if (!Number.isSafeInteger(result)) {
		$overflow(BigInt(left) + BigInt(right), type, place);
	}
	return result;
}

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}

function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\n  at ${place}`);
	process.exit(101);
}
