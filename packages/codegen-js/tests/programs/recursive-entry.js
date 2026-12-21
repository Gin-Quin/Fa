function $limit$() {
	$entry();
}

function RangeError$() {
	return 7;
}

function log() {
	console.log("called");
	return 0;
}

function $entry() {
	const both = false && true;
	const either = true || false;
	console.log(both, either);
	if (both) {
		$limit$();
	}
	console.log(either ? RangeError$() : 0);
	log();
}

try {
	$entry();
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
