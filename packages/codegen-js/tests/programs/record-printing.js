function show(point) {
	console.error(point === undefined ? "none" : `{ x = ${point.x}, y = ${point.y} }`);
	console.log(`point = ${point === undefined ? "none" : `{ x = ${point.x}, y = ${point.y} }`}`);
}

const point = {x: 1, y: 2};
console.log(`{ x = ${point.x}, y = ${point.y} }`);
const empty = {};
const line = {start: {...point}, open: false, weight: -0.0, end: undefined, empty: {...empty}};
console.log(`line = { start = { x = ${line.start.x}, y = ${line.start.y} }, open = ${line.open}, weight = ${line.weight}, end = ${line.end ?? "none"}, empty = {} }`);
line.weight = NaN;
line.end = 2.5;
console.log(`{ start = { x = ${line.start.x}, y = ${line.start.y} }, open = ${line.open}, weight = ${line.weight}, end = ${line.end ?? "none"}, empty = {} }`);
console.log("{}", "none");
show(point);
show(undefined);
