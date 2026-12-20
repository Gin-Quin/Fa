function shape(value) {
	const object = !Array.isArray(value);
	const tuple = Array.isArray(value);
	console.log(object, tuple, !Array.isArray(value) ? `{ x = ${value.x} }` : `(${value[0]}, ${value[1]})`);
}

function view(value) {
	const object = typeof value === "object";
	if (object) {
		console.log(object, value.x);
	} else {
		console.log(object, typeof value === "object" ? `{ x = ${value.x} }` : value);
	}
}

function print(value) {
	const text = String(value);
	console.log(text);
	console.log(`value=${value}`);
	const box = {item: value};
	console.log(`{ item = ${typeof box.item === "string" ? $quote(box.item) : box.item} }`);
}

const wide = {extra: false, x: 1};
const pair = [2, 3];
shape(wide);
shape(pair);
view(wide);
view("text");
print(1);
print("abc");
const box = {item: wide};
const copy = {item: typeof box.item === "object" ? {x: box.item.x} : box.item};
const same = typeof copy.item === "object" ? typeof box.item === "object" && copy.item.x === box.item.x : copy.item === box.item;
copy.item.x = 2;
const narrow = box;
console.log(`${same} { item = ${typeof narrow.item === "object" ? `{ x = ${narrow.item.x} }` : $quote(narrow.item)} } { item = ${typeof copy.item === "object" ? `{ x = ${copy.item.x} }` : $quote(copy.item)} }`);
const a = pair;
const b = !Array.isArray(a) ? {...a} : [...a];
const equalPair = !Array.isArray(a) ? !Array.isArray(b) && a.x === b.x : Array.isArray(a) && Array.isArray(b) && a[0] === b[0] && a[1] === b[1];
b[0] = 4;
const differentPair = !Array.isArray(a) ? Array.isArray(b) || a.x !== b.x : !Array.isArray(a) || !Array.isArray(b) || a[0] !== b[0] || a[1] !== b[1];
console.log(equalPair, differentPair);
const number = NaN;
const reflexive = typeof number === "object" ? number.x === number.x : number === number;
const isNumber = typeof number === "number";
console.log(reflexive, isNumber);

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
