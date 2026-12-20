function origin() {
	const point = {x: 0, y: 0};
	return point;
}

function shown(point) {
	const view = point;
	console.log(view.x);
}

const line = {start: {x: 1, y: 2}};
const start = line.start;
console.log(start.x, start.y);
const zero = origin();
console.log(zero.x, zero.y);
const small = {x: 1};
const large = {x: 9};
const chosen = small.x > large.x ? small : large;
console.log(chosen.x);
const three = {x: 3};
shown(three);
