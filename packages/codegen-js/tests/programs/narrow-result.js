function sum(left, right) {
	return $add(left, right, "Int8", "sum.fa:5:6", -128, 127);
}

console.log(sum(126, 1));
console.log(sum(127, 1));

function $add(left, right, type, place, minimum = Number.MIN_SAFE_INTEGER, maximum = Number.MAX_SAFE_INTEGER) {
	const result = left + right;
	if (result < minimum || result > maximum) {
		$overflow(BigInt(left) + BigInt(right), type, place);
	}
	return result;
}

function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\n  at ${place}`);
	process.exit(101);
}
