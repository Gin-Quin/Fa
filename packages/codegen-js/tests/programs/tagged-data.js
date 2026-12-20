const tuple = [1, "one"];
const pair = {$t: 3, value: tuple};
const name = {$t: 2, value: undefined};
const color = {$t: 0, value: 1};
const item = {$t: 1, value: "two"};
const id = {$t: 7, value: 12};
const nested = {$t: 8, value: id};
console.log(`Data.Pair((${pair.value[0]}, ${$quote(pair.value[1])})) Data.Name(${name.value === undefined ? "none" : $quote(name.value)}) Data.Color(${["red", "green"][color.value]}) Data.Item(${typeof item.value === "string" ? $quote(item.value) : item.value}) Outer.Box(Id.User(${nested.value.value}))`);
const copy = {...pair, value: [...pair.value]};
copy.value[0] = 2;
console.log(`Data.Pair((${copy.value[0]}, ${$quote(copy.value[1])})) Data.Pair((${pair.value[0]}, ${$quote(pair.value[1])}))`);
const center = {x: 1};
const mark = {$t: 5, center};
const changed = {...mark, center: {...mark.center}};
changed.center.x = 3;
console.log(`Drawing.Mark { center = { x = ${mark.center.x} } }`, `Drawing.Mark { center = { x = ${changed.center.x} } }`, `{ x = ${center.x} }`);
const value = id;
const user = value.$t === 7;
const empty = value.$t === 4;
console.log(user, empty);

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
