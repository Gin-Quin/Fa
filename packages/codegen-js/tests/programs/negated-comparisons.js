function equalities(left, right) {
	if (left !== right) {
		console.log("different");
	}
	console.log(left !== left, left === right);
}

function orderings(left, right) {
	const below = !(left < right);
	const atMost = !(left <= right);
	const above = !(left > right);
	const atLeast = !(left >= right);
	console.log(below, atMost, above, atLeast);
}

function surely(found) {
	if (found === undefined) {
		console.log("missing");
		return;
	}
	console.log("found", found ?? "none");
}

equalities(NaN, NaN);
orderings(NaN, 1.0);
orderings(1.0, NaN);
orderings(NaN, NaN);
orderings(1.0, 2.0);
surely(4);
surely(undefined);
