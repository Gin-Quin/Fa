function first(line) {
	return line.start.x;
}

let point = {x: 1, y: 2};
console.log(point.x, point.y);
const saved = point && {...point};
point.x = 5;
console.log(point.x, point.y, saved.x);
const line = {start: point && {...point}};
line.start.x = 7;
const x = first(line);
console.log(x, point.x, saved.x);
point = undefined;
const missing = point === undefined;
console.log(missing);
