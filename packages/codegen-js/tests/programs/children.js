function release(node, $pending) {
	if ($pending === undefined) return $drain(release, node);
	console.log(node.item);
	if (node.next !== undefined) $pending.push(release, node.next);
}

try {
	let $live$1 = false;
	const end = {item: 2, next: undefined};
	const first = {item: 1, next: end};
	$live$1 = true;
	try {
	} finally {
		if ($live$1) release(first);
	}
} catch (error) {
	$limit(error);
}

function $drain(destroy, value) {
	const pending = [destroy, value];
	while (pending.length) {
		const item = pending.pop();
		const visit = pending.pop();
		visit(item, pending);
	}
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
