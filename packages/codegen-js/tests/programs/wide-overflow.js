const high = 340282366920938463463374607431768211455n;
const product = $check(high * high, "UInt128", "main.fa:2:9", 0n, 340282366920938463463374607431768211455n);
console.log(String(product));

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
