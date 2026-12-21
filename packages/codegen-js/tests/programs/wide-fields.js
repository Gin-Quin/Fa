function read() {
	const item = {n: 3};
	return item;
}

const small = read();
const wide = (result => ({n: BigInt(result.n)}))(read());
const first = wide.n + 1n;
const list = [small, small];
const large = list.map(item => ({n: BigInt(item.n)}));
const second = large[0].n + 1n;
const copy = {n: Number(wide.n)};
const third = copy.n + 1;
const a = small;
const b = typeof a === "object" ? {n: BigInt(a.n)} : $toBigInt(a);
const equal = typeof a === "object" ? typeof b === "object" && BigInt(a.n) === b.n : $toBigInt(a) === b;
const number = 1n;
const numeric = typeof number === "bigint";
const size = BigInt(list.length);
console.log(String(first), String(second), third, equal, numeric, String(size));

function $toBigInt(value) {
	return typeof value === "number" ? BigInt(value) : value;
}
