const x = 250;
const wrapped = $wrapAdd(x, 10, 0, 255);
const clamped = Number($saturate(BigInt(x) + 10n, 0n, 255n));
const overflow = $toNumber($tryInteger(BigInt(x) + 10n, 0n, 255n));
const accepted = $toNumber($tryInteger(BigInt(x) + 5n, 0n, 255n));
const negative = $toNumber($tryInteger(-BigInt(x), 0n, 255n));
console.log(wrapped, clamped, overflow ?? "none", accepted ?? "none", negative ?? "none");
const maximum = 340282366920938463463374607431768211455n;
const power = $saturate($boundedPower(-2n, maximum), -170141183460469231731687303715884105728n, 170141183460469231731687303715884105727n);
const square = $tryInteger(maximum * maximum, 0n, 340282366920938463463374607431768211455n);
const product = $saturate(maximum * maximum, 0n, 340282366920938463463374607431768211455n);
const last = $tryInteger($boundedPower(3n, maximum), 0n, 340282366920938463463374607431768211455n);
console.log(String(power), String(square ?? "none"), String(product), String(last ?? "none"));

function $toNumber(value) {
	return typeof value === "bigint" ? Number(value) : value;
}

function $wrapAdd(left, right, minimum, maximum) {
	const result = left + right + 0;
	if (result >= minimum && result <= maximum) {
		return result;
	}
	const start = BigInt(minimum);
	const width = BigInt(maximum) - start + 1n;
	return Number(start + ((BigInt(left) + BigInt(right) - start) % width + width) % width);
}

function $saturate(value, minimum, maximum) {
	return value < minimum ? minimum : value > maximum ? maximum : value;
}

function $boundedPower(base, exponent) {
	return base ** (exponent < 128n ? exponent : 128n + exponent % 2n);
}

function $tryInteger(value, minimum, maximum) {
	return value < minimum || value > maximum ? undefined : value;
}
