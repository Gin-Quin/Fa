function pick(first, second) {
	const result = (first && {...first}) ?? {...second};
	result.x = $add(result.x, 2, "Integer", "records.fa:3:2");
	if (first === undefined) {
		console.log(result.x, second.x);
	} else {
		const present = first;
		console.log(result.x, present.x);
	}
}

const first = {x: 1};
const second = {x: 2};
pick(first, second);
pick(undefined, second);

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
