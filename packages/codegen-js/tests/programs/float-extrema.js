const low = Math.min(0.0, -0.0);
const high = Math.max(-0.0, 0.0);
const down = 1.0 / low;
const up = 1.0 / high;
const missing = Math.fround(Math.min(NaN, 1.0));
console.log(String(down), String(up), $float32Text(missing));

function $float32Text(value) {
	let digits = 1;
	while (digits < 9 && Math.fround(Number(value.toPrecision(digits))) !== value) {
		digits += 1;
	}
	return String(Number(value.toPrecision(digits)));
}
