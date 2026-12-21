try {
	const sharp = "Straße".toUpperCase();
	const sigma = "ΟΣ".toLowerCase();
	const middle = "  Fa  ".trim();
	const left = " left".trimStart();
	const right = "right ".trimEnd();
	console.log(`${sharp} ${sigma} ${middle} ${left} ${right}`);
	const pair = "😀";
	const low = pair[1];
	const bytes = $utf8Length("aé😀");
	const broken = $utf8Length(low);
	const good = pair.isWellFormed();
	const bad = low.isWellFormed();
	console.log(bytes, broken, good, bad);
	const points = Array.from("A😀á", unit => unit.codePointAt(0));
	const clusters = Array.from(new Intl.Segmenter("und").segment("A😀á"), part => part.segment);
	console.log(`[${points.join(", ")}]`, `[${clusters.map(item => $quote(item)).join(", ")}]`);
	const fields = ",a,,".split(",");
	const joined = fields.join("|");
	const units = pair.split("");
	const whole = units.join("");
	const repeated = pair.repeat(2);
	const prefixed = `x${repeated}`;
	console.log(`[${fields.map(item => $quote(item)).join(", ")}] ${joined} ${whole} ${prefixed}`);
	const first = "a-b-a".replace("-", "$$&");
	const all = "a-b-a".replaceAll("-", "$$$$");
	const separated = pair.replaceAll("", "-");
	const count = separated.length;
	const valid = separated.isWellFormed();
	console.log(`${first} ${all} ${count} ${valid}`);
	const before = "x".padStart(5, "ab");
	const after = "x".padEnd(3, "abc");
	const negative = "x".padStart(-1, "z");
	const nothing = "".repeat(9007199254740991);
	const zero = nothing.length;
	console.log(`${before} ${after} ${negative} ${zero}`);
} catch (error) {
	$limit(error);
}

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}

function $utf8Length(text) {
	let length = 0;
	for (const unit of text) {
		const point = unit.codePointAt(0);
		length += point < 128 ? 1 : point < 2048 ? 2 : point < 65536 ? 3 : 4;
	}
	return length;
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
