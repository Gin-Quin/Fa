function $stop$(number) {
	if (number > 0) {
		return number;
	}
	$stop("assertion failed", "main.fa:5:3");
}

console.log($stop$(1));
console.log($stop$($subtract(1, 1, "Integer", "main.fa:9:8")));

function $subtract(left, right, type, place) {
	const result = left - right;
	if (!Number.isSafeInteger(result)) {
		$overflow(BigInt(left) - BigInt(right), type, place);
	}
	return result;
}

function $overflow(exact, type, place) {
	$stop(`integer overflow: ${exact} doesn't fit in ${type}`, place);
}

function $stop(reason, place) {
	console.error(`stop: ${reason}\n  at ${place}`);
	process.exit(101);
}
