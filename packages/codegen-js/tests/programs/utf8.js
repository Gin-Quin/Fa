const encoded = $encodeUtf8("hé😀");
const text = $decodeUtf8(encoded);
console.log($bytesText(encoded), text);
const invalid = [97, 240, 159];
const data = Uint8Array.from(invalid);
const position = $decodeUtf8(data);
const replacement = $decodeUtf8Lossy(data);
console.log(`${position} ${replacement}`);
const half = "😀"[0];
const bytes = $encodeUtf8(half);
console.log($bytesText(bytes));

function $bytesText(bytes) {
	return "[" + bytes.join(", ") + "]";
}

function $encodeUtf8(text) {
	$encodeUtf8.codec ??= new TextEncoder();
	return $encodeUtf8.codec.encode(text);
}

function $decodeUtf8(bytes) {
	$decodeUtf8.codec ??= new TextDecoder("utf-8", {fatal: true, ignoreBOM: true});
	try {
		return $decodeUtf8.codec.decode(bytes);
	} catch (error) {
		if (!(error instanceof TypeError)) throw error;
		for (let index = 0; index < bytes.length;) {
			const start = index;
			const first = bytes[index++];
			if (first < 0x80) continue;
			if (first < 0xc2 || first > 0xf4) return start;
			const count = first < 0xe0 ? 1 : first < 0xf0 ? 2 : 3;
			if (index + count > bytes.length) return start;
			let min = first === 0xe0 ? 0xa0 : first === 0xf0 ? 0x90 : 0x80;
			let max = first === 0xed ? 0x9f : first === 0xf4 ? 0x8f : 0xbf;
			for (let n = 0; n < count; n++) {
				const next = bytes[index++];
				if (next < min || next > max) return start;
				min = 0x80;
				max = 0xbf;
			}
		}
		throw error;
	}
}

function $decodeUtf8Lossy(bytes) {
	$decodeUtf8Lossy.codec ??= new TextDecoder("utf-8", {ignoreBOM: true});
	return $decodeUtf8Lossy.codec.decode(bytes);
}
