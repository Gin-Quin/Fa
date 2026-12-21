function widen(x) {
	return x;
}

const x = 9007199254740993n;
const last = 9223372036854775807n;
const unsigned = 18446744073709551615n;
console.log(String(x), String(last), String(unsigned));
const low = -170141183460469231731687303715884105728n;
const high = 340282366920938463463374607431768211455n;
console.log(String(low), String(high));
const q = $bigDivide(-9223372036854775808n, 3n);
const r = Number($bigRemainder(-9223372036854775808n, 3n));
const s = $bigRemainder(last, -2n);
const one = widen(BigInt(r));
const same = one === BigInt(r);
const larger = high > low;
const power = $checkedBigPower(one, high, "Int128", "main.fa:1:1", -170141183460469231731687303715884105728n, 170141183460469231731687303715884105727n);
console.log(String(q), r, String(s), same, larger, String(power));
const list = [BigInt(r), x];
const small = Number(list[0]);
console.log(`[${list.join(", ")}]`, small);

function $bigDivide(left, right) {
	const quotient = left / right;
	return left % right !== 0n && (left < 0n) !== (right < 0n) ? quotient - 1n : quotient;
}

function $bigRemainder(left, right) {
	const remainder = left % right;
	return remainder !== 0n && (left < 0n) !== (right < 0n) ? remainder + right : remainder;
}

function $checkedBigPower(left, right, type, place, minimum, maximum) {
	const result = left ** (right < 128n ? right : 128n + right % 2n);
	if (result < minimum || result > maximum) {
		const exact = BigInt.asIntN(128, result) === result || BigInt.asUintN(128, result) === result;
		$overflow(exact ? result : `${left} ** ${right}`, type, place);
	}
	return result;
}

function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\n  at ${place}`);
	process.exit(101);
}
