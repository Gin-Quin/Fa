function trace(value) {
	console.log(value);
	return value;
}

const point = {x: 1, y: 2};
const line = {start: {x: point.x}, label: "A"};
line.start.x = 3;
console.log(point.x, line.start.x, line.label);
const $4 = {x: trace(4), z: trace(5), y: trace(6)};
const pair = {y: $4.y, x: $4.x};
pair.x = 7;
console.log(`{ y = ${pair.y}, x = ${pair.x} }`);
