function compare(left, right) {
	const same = left === right;
	const different = left !== right;
	const below = left < right;
	const atMost = left <= right;
	const above = left > right;
	const atLeast = left >= right;
	console.log(same, different, below, atMost, above, atLeast);
}

compare(NaN, NaN);
compare(1.0, NaN);
compare(-0.0, 0.0);
compare(-Infinity, 0.0);
compare(Infinity, 1.0);
