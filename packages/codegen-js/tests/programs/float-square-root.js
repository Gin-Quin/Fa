function root(value) {
	const result = Math.sqrt(value);
	const sign = 1.0 / result;
	console.log(String(value), String(result), String(sign));
}

function single(value) {
	const root$ = Math.fround(Math.sqrt(value));
	const floor = Math.floor(value);
	const ceiling = Math.ceil(value);
	const truncate = Math.trunc(value);
	const round = $round(value);
	const absolute = Math.abs(value);
	const nan = Number.isNaN(value);
	const finite = Number.isFinite(value);
	console.log($float32Text(value), $float32Text(root$), $float32Text(floor), $float32Text(ceiling), $float32Text(truncate), $float32Text(round), $float32Text(absolute), nan, finite);
}

root(2.0);
root(0.0);
root(-0.0);
root(-1.0);
root(16.0);
root(0.25);
root(1e-320);
root(1.7976931348623157e308);
root(NaN);
root(Infinity);
root(-Infinity);
single(2.0);
single(-2.5);
single(0.10000000149011612);
single(3.4028234663852886e38);
single(NaN);
single(-Infinity);
const wide = Math.sqrt(2.0);
const narrow = Math.fround(Math.sqrt(2.0));
console.log(String(wide), $float32Text(narrow));

function $float32Text(value) {
	let digits = 1;
	while (digits < 9 && Math.fround(Number(value.toPrecision(digits))) !== value) {
		digits += 1;
	}
	return String(Number(value.toPrecision(digits)));
}

function $round(value) {
	return value < 0 ? -Math.round(-value) : Math.round(value);
}
