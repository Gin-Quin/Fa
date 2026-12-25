function read(points) {
	const kept = points[0];
	console.log(kept.x, points[0].x);
}

const start = {x: 1};
let points = [{...start}];
read(points);
points[0].x = 2;
const kept = {...points[0]};
points[0].x = 3;
console.log(kept.x, points[0].x, 2);
points = undefined;
