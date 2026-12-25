function invoke(step) {
	step();
	step();
}

function add(total) {
	total.value = $add(total.value, 1, "Integer", "main.fa:1:1");
}

try {
	let total = 1;
	const increment = add.bind(undefined, { get value() { return total; }, set value($v) { total = $v; } });
	invoke(increment);
	console.log(total);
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
