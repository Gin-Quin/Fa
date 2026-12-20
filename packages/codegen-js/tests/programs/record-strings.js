const item = {name: "Ana \"%s\" \\ \n\r\t\x001 é🌟 ` ${x}", label: undefined};
const box = {item: {...item}, missing: undefined};
console.log(`before { item = ${box.item === undefined ? "none" : `{ name = ${$quote(box.item.name)}, label = ${box.item.label === undefined ? "none" : $quote(box.item.label)} }`}, missing = ${box.missing ?? "none"} } after`);
item.name = "";
item.label = "none";
let text = `{ name = ${$quote(item.name)}, label = ${item.label === undefined ? "none" : $quote(item.label)} }`;
console.log(text);
console.error(`{ name = ${$quote(item.name)}, label = ${item.label === undefined ? "none" : $quote(item.label)} } 42`);
console.log("name =", item.label ?? "none");
box.item = undefined;
console.log(`{ item = ${box.item === undefined ? "none" : `{ name = ${$quote(box.item.name)}, label = ${box.item.label === undefined ? "none" : $quote(box.item.label)} }`}, missing = ${box.missing ?? "none"} }`);
item.name = "\u0001\u007f";
text = `{ name = ${$quote(item.name)}, label = ${item.label === undefined ? "none" : $quote(item.label)} }`;
const unchanged = text === "{ name = \"\u0001\u007f\", label = \"none\" }";
console.log(unchanged);

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
