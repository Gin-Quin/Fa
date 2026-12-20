function points(a, b) {
	const same = a.x === b.x && a.y === b.y;
	const different = a.x !== b.x || a.y !== b.y;
	console.log(same, different);
}

function compare(a, b) {
	const same = a.start.x === b.start.x && a.start.y === b.start.y && a.label === b.label;
	const different = a.start.x !== b.start.x || a.start.y !== b.start.y || a.label !== b.label;
	console.log(same, different);
}

const a = {x: 1, y: 2};
const b = {x: 1, y: 2};
points(a, b);
b.x = 2;
points(a, b);
b.x = 1;
a.y = undefined;
points(a, b);
const start = {x: 1, y: -0.0};
const first = {start: {...start}, label: "A"};
const second = {start: {...start}, label: "A"};
second.start.y = 0.0;
compare(first, second);
second.start.x = 3;
compare(first, second);
second.start.x = 1;
second.start.y = 1.0;
compare(first, second);
second.start.y = 0.0;
second.label = "B";
compare(first, second);
first.start.y = NaN;
compare(first, first);
const empty = {};
const other = {};
const same = true;
const different = false;
console.log(same, different);
