function deep(depth) {
	if (depth < 0) {
		throw new $Failure("negative");
	}
	let result;
	try {
		result = deep($add(depth, 1, "Integer", "main.fa:7:10"));
	} catch ($caught) {
		if (!($caught instanceof $Failure)) {
			throw $caught;
		}
		const error = $caught.value;
		console.log("never printed");
		throw new $Failure(error);
	}
	return result;
}

try {
	try {
		console.log(deep(0));
	} catch ($caught) {
		if (!($caught instanceof $Failure)) {
			throw $caught;
		}
		console.log("never printed");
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

function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\n  at ${place}`);
	process.exit(101);
}

function $Failure(value) {
	this.value = value;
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
