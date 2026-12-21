try {
	const text = "a😀b";
	let index = 0;
	while (index < text.length) {
		const character = String.fromCodePoint(text.codePointAt(index));
		console.log(`${index}: ${character}`);
		index = index + character.length;
	}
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
