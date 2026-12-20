const both = false && $add(127, 1, "Int8", "main.fa:4:3", -128, 127) === 0;
const either = true || $negate(-128, "Int8", "main.fa:8:3", -128, 127) === 0;
console.log(both, either);
console.log(`score=${either ? $add(199, 1, "Score", "main.fa:12:3", 0, 200) : $subtract(0, 1, "Score", "main.fa:14:3", 0, 200)}`);
console.log($add(9007199254740991, 2, "Integer", "main.fa:20:7"));

function $add(left, right, type, place, minimum = Number.MIN_SAFE_INTEGER, maximum = Number.MAX_SAFE_INTEGER) {
	const result = left + right;
	if (result < minimum || result > maximum) {
		$overflow(BigInt(left) + BigInt(right), type, place);
	}
	return result;
}

function $subtract(left, right, type, place, minimum = Number.MIN_SAFE_INTEGER, maximum = Number.MAX_SAFE_INTEGER) {
	const result = left - right;
	if (result < minimum || result > maximum) {
		$overflow(BigInt(left) - BigInt(right), type, place);
	}
	return result;
}

function $negate(value, type, place, minimum = Number.MIN_SAFE_INTEGER, maximum = Number.MAX_SAFE_INTEGER) {
	const result = 0 - value;
	if (result < minimum || result > maximum) {
		$overflow(-BigInt(value), type, place);
	}
	return result;
}

function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\n  at ${place}`);
	process.exit(101);
}
