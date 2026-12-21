const result = Number($check(BigInt.asIntN(64, 1n << 53n), "Integer", "bits.fa:2:5", -9007199254740991, 9007199254740991));
console.log(result);

function $check(result, type, place, minimum = Number.MIN_SAFE_INTEGER, maximum = Number.MAX_SAFE_INTEGER) {
	if (result < minimum || result > maximum) {
		$overflow(result, type, place);
	}
	return result;
}

function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\n  at ${place}`);
	process.exit(101);
}
