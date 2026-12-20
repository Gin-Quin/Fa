const counter = {count: 8, open: true, label: undefined};
if (counter.open) {
	counter.count = $add(counter.count, 1, "Digit", "records.fa:3:3", 0, 9);
}
console.log(counter.count, counter.open, counter.label ?? "none");
counter.count = $add(counter.count, 1, "Digit", "records.fa:6:2", 0, 9);

function $add(left, right, type, place, minimum = Number.MIN_SAFE_INTEGER, maximum = Number.MAX_SAFE_INTEGER) {
	const result = left + right;
	if (result < minimum || result > maximum) {
		$overflow(BigInt(left) + BigInt(right), type, place);
	}
	return result;
}

function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\n  at ${place}`);
	process.exit(101);
}
