function pass(value) {
	const narrow = value;
	return narrow;
}

function compare(a, b) {
	const same = a === b;
	const different = a !== b;
	console.log(same, different);
}

function print(value) {
	const text = String(value ?? "none");
	const box = {item: value};
	console.log(`${value ?? "none"} ${text} { item = ${typeof box.item === "string" ? $quote(box.item) : box.item ?? "none"} }`);
}

const original = 42;
const result = pass(original);
const integer = result;
const wider = integer;
console.log(original, result, wider);
compare("a", "a");
compare("0", 0.0);
compare(NaN, NaN);
compare(-0.0, 0.0);
compare(undefined, undefined);
print("%s");
print(-0.0);
print(undefined);

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
