try {
	const base = 340282366920938463463374607431768211456n;
	const square = base * base;
	console.log(String(base), String(square));
	const q = $bigDivide(-7n, 2n);
	const r = $bigRemainder(-7n, 2n);
	const small = Number(-2n);
	const zero = 0n;
	const n = 15n;
	console.log(String(q), String(r), small, String(zero), String(n));
	const p = $bigPower(2n, 256n);
	const same = p === square;
	const opposite = -base;
	console.log(same, String(opposite));
} catch (error) {
	$limit(error);
}

function $bigDivide(left, right) {
	const quotient = left / right;
	return left % right !== 0n && (left < 0n) !== (right < 0n) ? quotient - 1n : quotient;
}

function $bigRemainder(left, right) {
	const remainder = left % right;
	return remainder !== 0n && (left < 0n) !== (right < 0n) ? remainder + right : remainder;
}

function $bigPower(left, right) {
	return left ** right;
}

function $limit(error) {
	if (!(error instanceof RangeError)) {
		throw error;
	}
	switch (error.message) {
		case "Maximum call stack size exceeded.":
		case "Maximum call stack size exceeded":
			console.error("stop: stack overflow");
			break;
		case "Out of memory":
		case "Out of memory: BigInt generated from this operation is too big":
		case "Maximum BigInt size exceeded":
		case "Invalid string length":
			console.error("stop: out of memory");
			break;
		default:
			throw error;
	}
	process.exit(101);
}
