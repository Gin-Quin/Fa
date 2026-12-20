const big = 9007199254740991;
console.log(big);
const zero = -3 * 0 + 0;
console.log(zero);
$negate(big, "Integer", "main.fa:6:1");
console.log($add(big, 1, "Integer", "main.fa:7:3"));

function $add(left, right, type, place) {
	const result = left + right;
	if (!Number.isSafeInteger(result)) {
		$overflow(BigInt(left) + BigInt(right), type, place);
	}
	return result;
}

function $negate(value, type, place) {
	const result = 0 - value;
	if (!Number.isSafeInteger(result)) {
		$overflow(-BigInt(value), type, place);
	}
	return result;
}

function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\n  at ${place}`);
	process.exit(101);
}
