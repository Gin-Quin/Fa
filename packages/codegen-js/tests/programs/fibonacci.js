function fib(n) {
	if (n < 2) {
		return n;
	}
	return $add(fib($subtract(n, 1, "Integer", "main.fa:5:6")), fib($subtract(n, 2, "Integer", "main.fa:5:19")), "Integer", "main.fa:5:2");
}

let i = 0;
while (i < 10) {
	console.log(`fib(${i}) = ${fib(i)}`);
	i = $add(i, 1, "Integer", "main.fa:11:6");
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
