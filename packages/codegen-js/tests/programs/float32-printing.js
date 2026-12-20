function show(value) {
	const text = $float32Text(value);
	console.log($float32Text(value), text);
}

show(0.10000000149011612);
show(16777216.0);
show(1.0000000200408773e21);
show(3.4028234663852886e38);
show(1.401298464324817e-45);
show(131072.125);
show(-131072.125);
show(0.30000001192092896);
show(1.0000001192092896);
show(10.003057479858398);
show(1.500000053056283e-7);
show(NaN);
show(Infinity);
show(-Infinity);
show(0.0);
show(-0.0);
const single = 0.10000000149011612;
const tie = 131072.125;
const either = 0.30000001192092896;
const values = {single, double: single, either};
const items = [single, tie];
console.log(`{ single = ${$float32Text(values.single)}, double = ${values.double}, either = ${typeof values.either === "string" ? $quote(values.either) : $float32Text(values.either)} } [${items.map(item => $float32Text(item)).join(", ")}]`);
const present = single;
const absent = undefined;
const number = single;
const word = "text";
console.log(`${present === undefined ? "none" : $float32Text(present)} ${absent === undefined ? "none" : $float32Text(absent)} ${typeof number === "number" ? $float32Text(number) : number} ${typeof word === "number" ? $float32Text(word) : word}`);
const text = present === undefined ? "none" : $float32Text(present);
const quoted = {either: word};
const pair = [single, absent];
console.log(`{ either = ${typeof quoted.either === "string" ? $quote(quoted.either) : $float32Text(quoted.either)} } (${$float32Text(pair[0])}, ${pair[1] === undefined ? "none" : $float32Text(pair[1])})`);
console.error(`${text} ${absent === undefined ? "none" : $float32Text(absent)}`);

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
