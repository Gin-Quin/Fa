function edit(value) {
	const copy = typeof value === "object" && !Array.isArray(value) ? {...value} : Array.isArray(value) ? [...value] : value;
	const point = typeof copy === "object" && !Array.isArray(copy);
	const pair = Array.isArray(copy);
	if (point) {
		console.log(point, pair, copy.x);
		copy.x = 7;
	} else if (pair) {
		console.log(point, pair, copy[0]);
		copy[0] = "b";
	} else {
		console.log(point, pair);
	}
	const text = typeof copy === "object" && !Array.isArray(copy) ? `{ x = ${copy.x} }` : Array.isArray(copy) ? `(${$quote(copy[0])}, ${copy[1]})` : copy ?? "none";
	const box = {item: typeof copy === "object" && !Array.isArray(copy) ? {...copy} : Array.isArray(copy) ? [...copy] : copy};
	console.log(`${typeof value === "object" && !Array.isArray(value) ? `{ x = ${value.x} }` : Array.isArray(value) ? `(${$quote(value[0])}, ${value[1]})` : value ?? "none"} ${text} { item = ${box.item === undefined ? "none" : typeof box.item === "object" && !Array.isArray(box.item) ? `{ x = ${box.item.x} }` : Array.isArray(box.item) ? `(${$quote(box.item[0])}, ${box.item[1]})` : $quote(box.item)} }`);
}

function compare(a, b) {
	const same = typeof a === "object" && !Array.isArray(a) ? typeof b === "object" && !Array.isArray(b) && a.x === b.x : Array.isArray(a) ? Array.isArray(b) && a[0] === b[0] && a[1] === b[1] : a === b;
	const different = typeof a === "object" && !Array.isArray(a) ? !(typeof b === "object" && !Array.isArray(b)) || a.x !== b.x : Array.isArray(a) ? !Array.isArray(b) || a[0] !== b[0] || a[1] !== b[1] : a !== b;
	console.log(same, different);
}

const point = {extra: true, x: 1};
const pair = ["a", 2];
const other = ["a", 2];
const plain = point;
edit(point);
edit(pair);
edit("x");
edit(undefined);
compare(plain, point);
compare(pair, other);
compare(pair, point);
compare("a", "a");

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
