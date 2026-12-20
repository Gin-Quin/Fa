const names = ["Ada", "Grace"];
console.log(`[${names.map(item => $quote(item)).join(", ")}]`);
console.log(`names = [${names.map(item => $quote(item)).join(", ")}]`);
const empty = [];
console.error(`[${names.map(item => $quote(item)).join(", ")}] [${empty.join(", ")}]`);
const box = {names};
const absent = undefined;
const pair = [empty, absent];
console.log(`{ names = ${box.names === undefined ? "none" : `[${box.names.map(item => $quote(item)).join(", ")}]`} } ([${pair[0].join(", ")}], ${pair[1] === undefined ? "none" : `[${pair[1].map(item => $quote(item)).join(", ")}]`}) ${absent === undefined ? "none" : `[${absent.map(item => $quote(item)).join(", ")}]`}`);
const values = [1, "two", undefined, "%s"];
console.log(`[${values.map(item => typeof item === "string" ? $quote(item) : item ?? "none").join(", ")}] true`);
const data = {$t: 0, value: names};
const choice = [data];
const test = Array.isArray(choice);
console.log(`${test} ${!Array.isArray(choice) ? `{ x = ${choice.x} }` : `[${choice.map(item => `Data.Names([${item.value.map(item1 => $quote(item1)).join(", ")}])`).join(", ")}]`} ${choice[0].value[0]}`);

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
