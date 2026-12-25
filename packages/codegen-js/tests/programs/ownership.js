function show(values) {
	console.log(`[${values.join(", ")}]`);
}

function consume(values) {
	release(values);
	values = undefined;
}

function release(values) {
	console.log("release", `[${values.join(", ")}]`);
}

try {
	let $live$0 = false;
	let items = [3, 5];
	$live$0 = true;
	let index = 1;
	const $index$2$0 = index;
	let snapshot = [...items];
	index = 0;
	items[$index$2$0] = 8;
	show(items);
	const take = consume;
	$live$0 = false;
	take(items);
	if ($live$0) {
		release(items);
		items = undefined;
	}
	$live$0 = false;
	release(snapshot);
	snapshot = undefined;
} catch (error) {
	$limit(error);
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
