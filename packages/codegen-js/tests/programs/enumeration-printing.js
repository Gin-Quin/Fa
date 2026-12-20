function show(value) {
	const text = value === undefined ? "none" : ["red", "green"][value];
	console.log(value === undefined ? "none" : ["red", "green"][value], text);
}

const color = 0;
console.log(["red", "green"][color]);
console.log(`color = ${["red", "green"][color]}`);
const item = {color, size: 3};
const pair = [1, "text"];
console.log(`{ color = ${["red", "green"][item.color]}, size = ${item.size} }`, `(${["red", "green"][pair[0]]}, ${$quote(pair[1])})`);
show(color);
show(undefined);
const status = 9;
const number = status;
console.log({0: "pending", 1: "active", 9: "archived"}[status], number);
console.error({0: "pending", 1: "active", 9: "archived"}[status]);

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
