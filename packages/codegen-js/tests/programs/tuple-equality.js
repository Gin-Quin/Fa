function compare(a, b) {
	const same = a[0] === b[0] && a[1] === b[1] && a[2][0] === b[2][0] && a[2][1] === b[2][1];
	const different = a[0] !== b[0] || a[1] !== b[1] || a[2][0] !== b[2][0] || a[2][1] !== b[2][1];
	console.log(same, different);
}

function optional(a, b) {
	const same = a !== undefined && a[0] === b[0] && a[1] === b[1];
	const missing = a === undefined;
	const present = undefined !== a;
	console.log(same, missing, present);
}

const inner = [0.0, true];
const a = [1, "one", [...inner]];
const b = [1, "one", [...inner]];
compare(a, b);
b[0] = 2;
compare(a, b);
b[0] = 1;
b[1] = "two";
compare(a, b);
b[1] = "one";
b[2][0] = -0.0;
compare(a, b);
b[2][1] = false;
compare(a, b);
b[2][1] = true;
compare(a, a);
a[2][0] = NaN;
compare(a, a);
const pair = [1, "one"];
optional(pair, pair);
optional(undefined, pair);
