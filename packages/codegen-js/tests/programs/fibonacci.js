function fib(n) {
	if (n < 2) {
		return n;
	}
	return $add(fib($subtract(n, 1, "Integer", "main.fa:5:6")), fib($subtract(n, 2, "Integer", "main.fa:5:19")), "Integer", "main.fa:5:2");
}

try {
	let i = 0;
	while (i < 10) {
		console.log(`fib(${i}) = ${fib(i)}`);
		i = $add(i, 1, "Integer", "main.fa:11:6");
	}
} catch (error) {
	$limit(error);
}

function $add(left, right, type, place) {
	const result = left + right;
	if (!Number.isSafeInteger(result)) {
		$overflow(BigInt(left) + BigInt(right), type, place);
	}
	return result;
}

function $subtract(left, right, type, place) {
	const result = left - right;
	if (!Number.isSafeInteger(result)) {
		$overflow(BigInt(left) - BigInt(right), type, place);
	}
	return result;
}

function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\n  at ${place}`);
	process.exit(101);
}

function $limit(error) {
	if (!(error instanceof RangeError)) {
		throw error;
	}
	switch (error.message) {
		case "Maximum call stack size exceeded.":
		case "Maximum call stack size exceeded":
			console.error("stop: stack overflow");
			break;
		case "Out of memory":
		case "Out of memory: BigInt generated from this operation is too big":
		case "Maximum BigInt size exceeded":
		case "Invalid string length":
			console.error("stop: out of memory");
			break;
		default:
			throw error;
	}
	process.exit(101);
}
