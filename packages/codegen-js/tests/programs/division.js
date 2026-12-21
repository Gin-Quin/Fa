const Math$ = Math.floor(0 / -5) + 0;
const zero = $floorRemainder(-4, 2);
const one = $power(0, 0);
console.log(Math$, zero, one);
const quotient = $check(Math.floor(-7 / 2) + 0, "Int8", "main.fa:2:1", -128, 127);
const remainder = $check($floorRemainder(7, -2), "Int8", "main.fa:3:2", -128, 127);
const square = $checkedPower(quotient, 2, "UInt8", "main.fa:4:3", 0, 255);
console.log(quotient, remainder, square);
const digit = $check($floorRemainder(-1, 9007199254740991), "UInt8", "main.fa:5:4", 0, 255);

function $floorRemainder(left, right) {
	const remainder = left % right;
	if (remainder !== 0 && (remainder < 0) !== (right < 0)) {
		return remainder + right;
	}
	return remainder + 0;
}

function $power(base, exponent) {
	let result = 1;
	while (exponent > 0) {
		if (exponent % 2 === 1) {
			result *= base;
		}
		exponent = Math.floor(exponent / 2);
		base *= base;
	}
	return result;
}

function $check(result, type, place, minimum = Number.MIN_SAFE_INTEGER, maximum = Number.MAX_SAFE_INTEGER) {
	if (result < minimum || result > maximum) {
		$overflow(result, type, place);
	}
	return result;
}

function $checkedPower(left, right, type, place, minimum = Number.MIN_SAFE_INTEGER, maximum = Number.MAX_SAFE_INTEGER) {
	const result = $power(left, right);
	if (result < minimum || result > maximum) {
		const exponent = Math.min(right, 128 + right % 2);
		const power = BigInt(left) ** BigInt(exponent);
		const exact = BigInt.asIntN(128, power) === power || BigInt.asUintN(128, power) === power ? power : `${left} ** ${right}`;
		$overflow(exact, type, place);
	}
	return result;
}

function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\n  at ${place}`);
	process.exit(101);
}
