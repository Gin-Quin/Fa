function inspect(input) {
	const tuple = Array.isArray(input);
	const object = typeof input === "object" && input.$t === undefined && !Array.isArray(input);
	const item = input?.$t === 0;
	console.log(tuple, object, item, input === undefined ? "none" : input?.$t === 0 ? `Box.Item { x = ${input.x} }` : typeof input === "object" && input.$t === undefined && !Array.isArray(input) ? `{ x = ${input.x} }` : `(${input[0]}, ${$quote(input[1])})`);
}

const object = {x: 1};
const tuple = [1, "one"];
const item = {$t: 0, ...object};
inspect(object);
inspect(tuple);
inspect(item);
inspect(undefined);
const maybe = {$t: 1, value: object};
const absent = {$t: 1, value: undefined};
console.log(typeof maybe.value === "object" ? `Box.Maybe { x = ${maybe.value.x} }` : "Box.Maybe(none)", typeof absent.value === "object" ? `Box.Maybe { x = ${absent.value.x} }` : "Box.Maybe(none)");
const copy = {...maybe, value: maybe.value && {...maybe.value}};
copy.value.x = 2;
console.log(typeof copy.value === "object" ? `Box.Maybe { x = ${copy.value.x} }` : "Box.Maybe(none)", typeof maybe.value === "object" ? `Box.Maybe { x = ${maybe.value.x} }` : "Box.Maybe(none)");
const number = {$t: 2, value: NaN};
const same = number === undefined ? number === undefined : number.value === number.value;
const different = number === undefined ? number !== undefined : number.value !== number.value;
console.log(same, different);
const text = {$t: 3, value: "%s"};
console.log(`Box.Text(${$quote(text.value)}) after`);

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
