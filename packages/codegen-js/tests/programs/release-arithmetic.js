const signed = Number($wrap(127n + 1n, -128n, 127n));
const unsigned = Number($wrap(0n - 1n, 0n, 255n));
const refined = Number($wrap(1n - 4n, 2n, 4n));
const opposite = Number($wrap(-(-128n), -128n, 127n));
const quotient = Number($wrap($bigDivide(-128n, -1n), -128n, 127n));
console.log(signed, unsigned, refined, opposite, quotient);
const high = 340282366920938463463374607431768211455n;
const product = $wrap(high * high, 0n, 340282366920938463463374607431768211455n);
const power = Number($wrap($wrapPower(high, high, 256n), 0n, 255n));
const square = $wrap($wrapPower(high, 2n, 340282366920938463463374607431768211456n), 0n, 340282366920938463463374607431768211455n);
const large = $wrap($wrapPower(2n, high, 18446744073709551616n), -9223372036854775808n, 9223372036854775807n);
console.log(String(product), power, String(square), String(large));
const a = $integer(9007199254740991 + 1);
const b = $integer(a + 1);
const c = $integer(a - b);
console.log(a, b, c);

function $bigDivide(left, right) {
	const quotient = left / right;
	return left % right !== 0n && (left < 0n) !== (right < 0n) ? quotient - 1n : quotient;
}

function $wrap(value, minimum, maximum) {
	const width = maximum - minimum + 1n;
	return minimum + ((value - minimum) % width + width) % width;
}

function $wrapPower(base, exponent, width) {
	let result = 1n;
	base %= width;
	while (exponent > 0n) {
		if (exponent % 2n === 1n) {
			result = result * base % width;
		}
		exponent /= 2n;
		base = base * base % width;
	}
	return result;
}

function $integer(value, minimum = -Infinity, maximum = Infinity) {
	if (typeof value === "number" && (!Number.isFinite(value) || value < minimum || value > maximum)) {
		console.error("stop: Integer outside the proven range");
		process.exit(101);
	}
	return value;
}
