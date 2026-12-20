function show(value) {
	const named = typeof value === "number";
	const box = {item: value};
	console.log(`${named} ${typeof value === "number" ? ["red", "green"][value] : value ?? "none"} { item = ${box.item === undefined ? "none" : typeof box.item === "string" ? $quote(box.item) : ["red", "green"][box.item]} }`);
}

show(1);
show("1");
show(undefined);

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
