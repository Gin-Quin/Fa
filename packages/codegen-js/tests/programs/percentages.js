const half = 50 / 100;
const part = 12.5 / 100;
const fraction = half;
const small = Math.fround(half);
console.log($percentageText(half), $percentageText(part), String(fraction), $float32Text(small));
const sum = half + part;
const difference = half - part;
const square = half * half;
const quotient = half / part;
const negative = -half;
const magnitude = Math.abs(negative);
console.log($percentageText(sum), $percentageText(difference), $percentageText(square), String(quotient), $percentageText(negative), $percentageText(magnitude));
const left = half * 40.0;
const right = 40.0 * half;
const single = 0.20000000298023224;
const result = Math.fround(single * half);
console.log(String(left), String(right), $float32Text(result));
const greater = half > part;
const less = negative <= part;
const equal = half === half;
const unequal = half !== half;
console.log(greater, less, equal, unequal);
const label = "title";
const either = half;
const data = {half: either, label};
const items = [half, part];
const present = half;
const absent = undefined;
const text = present === undefined ? "none" : $percentageText(present);
console.log(`{ half = ${typeof data.half === "string" ? $quote(data.half) : $percentageText(data.half)}, label = ${typeof data.label === "string" ? $quote(data.label) : $percentageText(data.label)} } [${items.map(item => $percentageText(item)).join(", ")}] ${text} ${absent === undefined ? "none" : $percentageText(absent)}`);
const decimal = 0.30000000000000004 / 100;
const rounded = 1.2345678901234567 / 100;
const tie = 12345678901234.25 / 100;
const opposite = -tie;
console.log($percentageText(decimal), $percentageText(rounded), $percentageText(tie), $percentageText(opposite));
const zero = 0 / 100;
const minus = -zero;
const product = half * minus;
const infinite = half / product;
const nan = NaN / 100;
const infinity = Infinity / 100;
console.log($percentageText(product), String(infinite), $percentageText(nan), $percentageText(infinity));

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}

function $float32Text(value) {
	let digits = 1;
	while (digits < 9 && Math.fround(Number(value.toPrecision(digits))) !== value) {
		digits += 1;
	}
	return String(Number(value.toPrecision(digits)));
}

function $percentageText(value) {
	return String(Number((value * 100).toPrecision(15))) + "%";
}
