//## $link
//# `$link` finds a function by its name among the libraries that the process holds, as a linker
//# does. The program looks for it at its first call.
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
//## $load
//# A library that is not found can be a part of the one of the system, like that of the
//# mathematical functions.

function $load(names, folders) {
	const [end, flags] = process.platform === "darwin" ? [".dylib", 10] : [".so", 258];
	for (const name of names) {
		const file = `lib${name}${end}`;
		const paths = [...folders.map(folder => `${folder}/${file}`), file];
		paths.some(path => $c.dlopen($toC(path), flags) !== null);
	}
}
