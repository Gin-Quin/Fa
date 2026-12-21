try {
	const text = "Fa!";
	let copy = "";
	let index = 0;
	while (index < text.length) {
		const unit = text[index];
		copy = copy + unit;
		index = index + 1;
	}
	const same = copy === text;
	console.log(`${copy} ${same}`);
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
