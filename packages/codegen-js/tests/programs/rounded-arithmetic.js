const a = $integer(9007199254740991 + 1);
const b = $integer(a + 1);
const c = $integer(a - b);
console.log(a, b, c);

function $integer(value, minimum = -Infinity, maximum = Infinity) {
	if (typeof value === "number" && (!Number.isFinite(value) || value < minimum || value > maximum)) {
		console.error("stop: Integer outside the proven range");
		process.exit(101);
	}
	return value;
}
