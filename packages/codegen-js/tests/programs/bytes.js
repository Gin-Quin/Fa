try {
	const items = [1, 2, 255];
	const data = Uint8Array.from(items);
	data[1] = 9;
	const part = data.slice(1, 3);
	part[0] = 5;
	const filled = $filledBytes(2, 7);
	const count = filled.length;
	console.log(`[${items.join(", ")}]`, $bytesText(data), $bytesText(part), $bytesText(filled), count);
	const other = $filledBytes(count, 7);
	const same = $equalBytes(filled, other);
	const different = $equalBytes(part, filled);
	const missing = !$equalBytes(part, data);
	const text = $bytesText(filled);
	console.log(same, different, missing, text);
	const plain = Array.from(data);
	plain[0] = 9;
	const tail = plain.slice(1, 3);
	console.log(`[${tail.join(", ")}]`, $bytesText(data));
	const choice = data.slice();
	const bytes = ArrayBuffer.isView(choice);
	const array_kind = Array.isArray(choice);
	console.log(bytes, array_kind, Array.isArray(choice) ? `[${choice.join(", ")}]` : $bytesText(choice));
	const original = {data: data.slice()};
	const copied = {...original, data: original.data.slice()};
	copied.data[0] = 8;
	console.log(`{ data = ${$bytesText(original.data)} }`, `{ data = ${$bytesText(copied.data)} }`);
} catch (error) {
	$limit(error);
}

function $filledBytes(length, value) {
	const bytes = new Uint8Array(length);
	if (value !== 0) bytes.fill(value);
	return bytes;
}

function $equalBytes(left, right) {
	return left.length === right.length && left.every((value, index) => value === right[index]);
}

function $bytesText(bytes) {
	return "[" + bytes.join(", ") + "]";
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
