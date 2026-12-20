const first = {x: 1};
const view = {...first};
first.x = 2;
console.log(view.x, first.x);
const base = {x: 3};
const edited = {...base};
edited.x = 4;
console.log(base.x, edited.x);
const counter = {value: 0};
while (counter.value < 2) {
	const before = {...counter};
	counter.value = counter.value + 1;
	console.log(before.value, counter.value);
}
const point = {x: 6};
const line = {start: {...point}};
line.start.x = 7;
console.log(point.x, line.start.x);
const small = {x: 1};
const large = {x: 9};
const picked = line.start.x > 0 ? {...small} : {...large};
picked.x = 8;
console.log(small.x, large.x, picked.x);
