const text = "😀a😀";
const low = text[1];
const high = text[0];
const has = text.includes(low);
const first = text.startsWith(high);
const final = text.endsWith(low);
console.log(has, first, final);
const initial = $position(text.indexOf(low));
const last = $toBigInt($position(text.lastIndexOf(low)));
const missing = $toBigInt($position(text.indexOf("z")));
console.log(initial ?? "none", String(last ?? "none"), String(missing ?? "none"));
const start = $position(text.indexOf(""));
const end = $position(text.lastIndexOf(""));
const everywhere = "".includes("");
console.log(start ?? "none", end ?? "none", everywhere);
const absent = "a".includes("aa");
const overlap = $position("aaa".lastIndexOf("aa"));
console.log(absent, overlap ?? "none");

function $toBigInt(value) {
	return typeof value === "number" ? BigInt(value) : value;
}

function $position(index) {
	return index < 0 ? undefined : index;
}
