const number = 999999999;
$multiply(number, number, "Count", "main.fa:9:4", 0, 255);
console.log("unreachable");

function $multiply(left, right, type, place, minimum = Number.MIN_SAFE_INTEGER, maximum = Number.MAX_SAFE_INTEGER) {
	const result = left * right + 0;
	if (result < minimum || result > maximum) {
		$overflow(BigInt(left) * BigInt(right), type, place);
	}
	return result;
}

function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\n  at ${place}`);
	process.exit(101);
}
