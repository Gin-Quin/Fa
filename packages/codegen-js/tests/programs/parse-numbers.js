const signed = $parseInteger("-340282366920938463463374607431768211456");
const padded = $parseInteger("+00042");
const space = $parseInteger(" 42");
const suffix = $parseInteger("42n");
console.log(String(signed ?? "none"), String(padded ?? "none"), String(space ?? "none"), String(suffix ?? "none"));
const decimal = $parseFloat(".125");
const infinity = $parseFloat("1e400");
const nan = $parseFloat("NaN");
const hexadecimal = $parseFloat("0x10");
const invalid = $parseFloat("1e");
console.log(String(decimal ?? "none"), String(infinity ?? "none"), String(nan ?? "none"), String(hexadecimal ?? "none"), String(invalid ?? "none"));

function $parseInteger(text) {
	return /^[+-]?[0-9]+$/.test(text) ? BigInt(text) : undefined;
}

function $parseFloat(text) {
	return /^(?:[+-]?(?:Infinity|(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?)|NaN)$/.test(text) ? Number(text) : undefined;
}
