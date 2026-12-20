const tenth = 0.10000000149011612;
const fifth = 0.20000000298023224;
const sum = Math.fround(tenth + fifth);
const wide_sum = 0.1 + 0.2;
console.log($float32Text(sum), String(wide_sum));
const product = Math.fround(tenth * tenth);
const wide_product = 0.1 * 0.1;
console.log($float32Text(product), String(wide_product));
const third = Math.fround(1.0 / 3.0);
const wide_third = 1.0 / 3.0;
console.log($float32Text(third), String(wide_third));
const largest = 3.4028234663852886e38;
const overflow = Math.fround(largest * 2.0);
const wide_overflow = 3.4028234663852886e38 * 2.0;
console.log($float32Text(overflow), String(wide_overflow));
const smallest = 1.401298464324817e-45;
const half = Math.fround(smallest / 2.0);
const wide_half = 1.401298464324817e-45 / 2.0;
console.log($float32Text(smallest), $float32Text(half), String(wide_half));
const above = 16777217;
const rounded = Math.fround(above);
const tie = Math.fround(16777219);
const narrowed = Math.fround(0.1);
console.log($float32Text(rounded), $float32Text(tie), $float32Text(narrowed));
const widened = narrowed;
const kept = Math.fround(narrowed);
console.log(String(widened), $float32Text(kept));
const quotient = Math.fround($floorDivide(1.0, tenth));
const remainder = Math.fround($floorRemainder(1.0, tenth));
const power = Math.fround(Math.pow(2.0, 10.0));
const cube = Math.fround(Math.pow(0.5, 3.0));
const negative = -0.5;
console.log($float32Text(quotient), $float32Text(remainder), $float32Text(power), $float32Text(cube), $float32Text(negative));

function $floorDivide(left, right) {
	const remainder = left % right;
	let quotient = (left - remainder) / right;
	if (remainder !== 0 && (remainder < 0) !== (right < 0)) {
		quotient -= 1;
	}
	const floor = Math.floor(quotient);
	return quotient - floor > 0.5 ? floor + 1 : floor;
}

function $floorRemainder(left, right) {
	const remainder = left % right;
	if (remainder !== 0 && (remainder < 0) !== (right < 0)) {
		return remainder + right;
	}
	return remainder + 0;
}

function $float32Text(value) {
	let digits = 1;
	while (digits < 9 && Math.fround(Number(value.toPrecision(digits))) !== value) {
		digits += 1;
	}
	return String(Number(value.toPrecision(digits)));
}
