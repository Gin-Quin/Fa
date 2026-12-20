const box = {point: undefined};
const missing = box.point === undefined;
console.log(missing);
box.point = {x: 1};
const copy = {...box, point: box.point && {...box.point}};
if (copy.point !== undefined) {
	const point = copy.point && {...copy.point};
	point.x = 2;
	box.point = {x: 3};
	const previous = copy.point && {...copy.point};
	const current = box.point && {...box.point};
	console.log(previous.x, point.x, current.x);
}
