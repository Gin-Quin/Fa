function find(key) {
	if (key > 0) {
		return key;
	}
	return undefined;
}

function fallback(value) {
	console.log("fallback");
	return value;
}

function either(first, second) {
	return first ?? second;
}

function orMinusOne(key) {
	const found = find(key);
	return found ?? -1;
}

function chain(first, second) {
	return first ?? second ?? -1;
}

console.log(either(5, 6), either(undefined, 7));
console.log(orMinusOne(8), orMinusOne(-8));
console.log(chain(4, 5), chain(undefined, 2), chain(undefined, undefined));
console.log(find(6) ?? fallback(2));
console.log(find(-6) ?? fallback(3));
