function swapped(pair) {
	const result = [pair[1], pair[0]];
	return result;
}

function shifted(pair) {
	const next = [...pair];
	next[0] = next[0] + 1;
	return next;
}

const first = [1, 0];
const second = [...first];
second[0] = 2;
console.log(first[0], second[0]);
const same = swapped(first);
const next = shifted(first);
first[1] = 2;
same[0] = 3;
next[0] = 4;
console.log(first[1], same[0], next[0]);
const point = {x: 5, y: 6};
const entry = ["point", point];
const box = {pair: [...first], label: "box"};
const copy = [entry[0], {...entry[1]}];
copy[1].x = 7;
box.pair[0] = 8;
console.log(entry[1].x, entry[1].y, copy[1].x, box.pair[0]);
const nested = [[...first], {...box, pair: [...box.pair]}];
const other = [[...nested[0]], {...nested[1], pair: [...nested[1].pair]}];
other[0][0] = 9;
other[1].pair[0] = 10;
box.pair[1] = 11;
console.log(nested[0][0], nested[1].pair[0], other[0][0], other[1].pair[0], nested[1].pair[1]);
let maybe = undefined;
let kept = maybe && [...maybe];
console.log(kept === undefined ? "none" : `(${kept[0]}, ${kept[1]})`);
maybe = [...first];
kept = maybe && [...maybe];
kept[0] = 12;
console.log(maybe === undefined ? "none" : `(${maybe[0]}, ${maybe[1]})`, kept === undefined ? "none" : `(${kept[0]}, ${kept[1]})`);
const counter = [0, 0];
let previous;
while (counter[0] < 3) {
	previous = [...counter];
	counter[0] = counter[0] + 1;
	previous[0] = previous[0] + 2;
	console.log(counter[0], previous[0]);
}
