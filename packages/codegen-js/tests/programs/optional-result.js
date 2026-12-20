function halve(number) {
	const remainder = $floorRemainder(number, 2);
	const odd = remainder !== 0;
	if (odd) {
		return undefined;
	}
	return Math.floor(number / 2) + 0;
}

function show(number) {
	const half = halve(number);
	const missing = half === undefined;
	if (missing) {
		console.log("odd");
	} else {
		const exact = half;
		console.log(exact + 1);
	}
}

show(12);
show(7);

function $floorRemainder(left, right) {
	const remainder = left % right;
	if (remainder !== 0 && (remainder < 0) !== (right < 0)) {
		return remainder + right;
	}
	return remainder + 0;
}
