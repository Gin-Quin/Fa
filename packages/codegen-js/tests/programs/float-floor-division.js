function show(left, right) {
	const quotient = $floorDivide(left, right);
	const remainder = $floorRemainder(left, right);
	const rebuilt = quotient * right + remainder;
	console.log(String(quotient), String(remainder), String(rebuilt));
}

function signs(left, right) {
	const quotient = 1.0 / $floorDivide(left, right);
	const remainder = 1.0 / $floorRemainder(left, right);
	console.log(String(quotient), String(remainder));
}

show(7.5, 2.0);
show(-7.5, 2.0);
show(7.5, -2.0);
show(-7.5, -2.0);
show(1.0, 0.1);
show(0.3, 0.1);
show(1e300, 3.0);
show(-1e-20, 1.0);
show(1e-20, -1.0);
show(1.0, 0.0);
show(Infinity, 2.0);
show(-1.0, Infinity);
show(1.0, -Infinity);
show(1.0, Infinity);
show(NaN, 2.0);
show(2.0, NaN);
signs(0.0, 2.0);
signs(-0.0, 2.0);
signs(0.0, -2.0);
signs(-6.0, 3.0);
signs(6.0, -3.0);
const ratio = 7.5;
const whole = $floorDivide(ratio, 2.0);
const rest = $floorRemainder(ratio, 0.0);
console.log(String(whole), String(rest));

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
