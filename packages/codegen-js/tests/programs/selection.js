function pick(items, i) {
	const selected = [i];
	return selected;
}

function miss() {
	const selected = undefined;
	return selected;
}

let items = [2, 4];
const key = pick(items, 1);
const $keys$2 = key;
$parent(items, $keys$2)[$keys$2.at(-1)] = 7;
console.log(items[0], items[1]);
const missing = miss();
const $keys$4 = missing;
const $present$4 = $keys$4 !== undefined;
console.log(($present$4 ? $parent(items, $keys$4)[$keys$4.at(-1)] : undefined) ?? "none");

function $parent(owner, keys) {
	for (let i = 0; i < keys.length - 1; i++) {
		owner = typeof keys[i] === "function" ? keys[i](owner) : owner[keys[i]];
	}
	return owner;
}
