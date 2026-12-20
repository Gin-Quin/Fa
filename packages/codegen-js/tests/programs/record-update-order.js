function show(value) {
	console.log("value", value);
	return value;
}

const point = {x: 1, y: 2};
point.x = point.x + 2;
point.y = 8;
console.log(point.x, point.y);
const $2 = point.y;
const $3 = point.x;
point.x = $2;
point.y = $3;
console.log(point.x, point.y);
const $4 = show(point.y);
const $5 = show(point.x);
point.x = $4;
point.y = $5;
console.log(point.x, point.y);
