function inspect(value) {
	const small = typeof value === "number";
	const large = typeof value === "bigint";
	console.log(`${value} ${small} ${large}`);
}

const small = 3;
const large = 3n;
const a = small;
const b = large;
const same = $toBigInt(a) === $toBigInt(b);
console.log(same);
inspect(a);
inspect(b);
inspect("3");

function $toBigInt(value) {
	return typeof value === "number" ? BigInt(value) : value;
}
