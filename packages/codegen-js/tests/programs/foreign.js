import { CFunction, dlopen, JSCallback, toArrayBuffer } from "bun:ffi";

const $functions = [];
const $callbacks = [];
const $c = dlopen(process.platform === "darwin" ? "libSystem.B.dylib" : "libc.so.6", {
	dlopen: { args: ["ptr", "i32"], returns: "ptr" },
	dlsym: { args: ["i64", "ptr"], returns: "ptr" }
}).symbols;

function $link(name, returns, ...args) {
	const ptr = $c.dlsym(process.platform === "darwin" ? -2 : 0, $toC(name));
	if (ptr === null) {
		console.error(`stop: no library has the C function "${name}". Name its library in \`build.link\` of \`package.fa\`, and its folder in \`build.libraryPaths\``);
		process.exit(101);
	}
	return CFunction({ ptr, args, returns });
}

function $toC(text) {
	return new TextEncoder().encode(text + "\0");
}

function $fromC(pointer) {
	return new TextDecoder("utf-8", { ignoreBOM: true }).decode(toArrayBuffer(pointer));
}

function $memory(pointer, size) {
	return new DataView(size === 0 ? new ArrayBuffer(0) : toArrayBuffer(pointer, 0, size));
}

function length(value0) {
	return ($functions[0] ??= $link("strlen", "u64", "ptr"))($toC(value0));
}

function parse(value0) {
	return ($functions[1] ??= $link("atof", "f64", "ptr"))($toC(value0));
}

function find(value0) {
	return ($functions[2] ??= $link("getenv", "ptr", "ptr"))($toC(value0)) ?? undefined;
}

function sort(value0, value1, value2) {
	const block0 = new DataView(new ArrayBuffer(value0.value.length * 4));
	value0.value.forEach((item, index) => {
		block0.setInt32(index * 4, item, true);
	});
	($functions[3] ??= $link("qsort", "void", "ptr", "u64", "u64", "ptr"))(block0, value1, value2, ($callbacks[6] ??= new JSCallback(descending, { args: ["ptr", "ptr"], returns: "i32" })).ptr);
	value0.value = Array.from({ length: value0.value.length }, (_, index) => block0.getInt32(index * 4, true));
}

function copy_point(value0, value1, value2) {
	const block0 = new DataView(new ArrayBuffer(8));
	block0.setFloat32(0, value0.value.x, true);
	block0.setUint8(4, value0.value.tag, true);
	const block1 = new DataView(new ArrayBuffer(8));
	block1.setFloat32(0, value1.x, true);
	block1.setUint8(4, value1.tag, true);
	const result = ($functions[4] ??= $link("memcpy", "ptr", "ptr", "ptr", "u64"))(block0, block1, value2);
	value0.value.x = block0.getFloat32(0, true);
	value0.value.tag = block0.getUint8(4, true);
	return result;
}

function item(value0) {
	const memory = $memory(value0, 4);
	return memory.getInt32(0, true);
}

function descending(a, b) {
	const first = item(a);
	const second = item(b);
	const above = first > second;
	if (above) {
		return -1;
	}
	return 1;
}

const size = length("été");
const number = parse("-1.5");
const found = find("FA_NO_SUCH_NAME");
const missing = found === undefined;
console.log(String(size), String(number), missing);
let numbers = [2, 3, 1];
sort({ get value() { return numbers; }, set value($v) { numbers = $v; } }, 3n, 4n);
console.log(`[${numbers.join(", ")}]`);
const point = {x: 1.5, tag: 7};
let copied = {x: 0.0, tag: 0};
const target = copy_point({ get value() { return copied; }, set value($v) { copied = $v; } }, point, 8n);
console.log(`{ x = ${$float32Text(copied.x)}, tag = ${copied.tag} }`);

function $float32Text(value) {
	let digits = 1;
	while (digits < 9 && Math.fround(Number(value.toPrecision(digits))) !== value) {
		digits += 1;
	}
	return String(Number(value.toPrecision(digits)));
}
