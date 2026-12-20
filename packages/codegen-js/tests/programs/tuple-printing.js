function show(maybe, pair) {
	console.log(maybe === undefined ? "none" : `(${maybe[0]}, ${maybe[1]})`, `(${pair[0]}, ${pair[1]})`);
}

const items = [1, -0.5, true, "one", undefined];
console.log(`(${items[0]}, ${items[1]}, ${items[2]}, ${$quote(items[3])}, ${items[4] === undefined ? "none" : $quote(items[4])})`);
const name = [1, "Ana \"%s\" \\ \n\r\t\0 é ` ${x}"];
const at = [2, 3];
const place = {at, label: "none"};
const pair = [name, place];
console.log(`pair = ((${pair[0][0]}, ${$quote(pair[0][1])}), { at = (${pair[1].at[0]}, ${pair[1].at[1]}), label = ${pair[1].label === undefined ? "none" : $quote(pair[1].label)} })`);
const zero = [1, -0.0];
console.log("before", `(${zero[0]}, ${zero[1]})`, 2, "after");
const four = [4, 5];
show(undefined, four);
const strange = [NaN, undefined];
console.error(`(${strange[0]}, ${strange[1] ?? "none"})`);

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
