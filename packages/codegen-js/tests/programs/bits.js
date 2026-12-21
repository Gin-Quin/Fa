const a = 12;
const b = 10;
const both = a & b & 255;
const either = (a | b) & 255;
const one = (a ^ b) & 255;
const opposite = ~a & 255;
const up = a << 2 & 255;
const down = (a & 255) >>> 2;
console.log(both, either, one, opposite, up, down);
const signed = -8;
const right = signed << 24 >> 24 >> 1;
const inverted = ~signed << 24 >> 24;
const left = signed << 4 << 24 >> 24;
const dropped = 128 << 1 & 255;
console.log(right, inverted, left, dropped);
const top = 1 << 31 >>> 0;
const positive = 4294967295 >>> 0 >>> 1;
const full = (top | positive) >>> 0;
const unsigned = ~0 & 65535;
const negative = 1 << 15 << 16 >> 16;
console.log(top, positive, full, unsigned, negative);
const n = 1000000;
const large = Number($check(BigInt.asIntN(64, BigInt(n) << 20n), "Integer", "bits.fa:11:2", -9007199254740991, 9007199254740991));
const complement = Number($check(BigInt.asIntN(64, ~BigInt(n)), "Integer", "bits.fa:12:2", -9007199254740991, 9007199254740991));
const bits = Number($check(BigInt.asIntN(64, BigInt(n) ^ 255n), "Integer", "bits.fa:13:2", -9007199254740991, 9007199254740991));
console.log(large, complement, bits);
const big = 9000000000000000000n;
const amount = 60;
const high = BigInt.asIntN(64, big) >> BigInt(amount);
const low = BigInt.asIntN(64, big & 255n);
const highBit = BigInt.asUintN(64, 1n << 63n);
const count = 63n;
const first = BigInt.asUintN(64, highBit) >> count;
console.log(String(high), String(low), String(highBit), String(first));
const largest = BigInt.asUintN(128, 1n << 127n);
const sign = BigInt.asIntN(128, -170141183460469231731687303715884105728n) >> 127n;
const all = BigInt.asUintN(128, ~0n);
console.log(String(largest), String(sign), String(all));

function $check(result, type, place, minimum = Number.MIN_SAFE_INTEGER, maximum = Number.MAX_SAFE_INTEGER) {
	if (result < minimum || result > maximum) {
		$overflow(result, type, place);
	}
	return result;
}

function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\n  at ${place}`);
	process.exit(101);
}
