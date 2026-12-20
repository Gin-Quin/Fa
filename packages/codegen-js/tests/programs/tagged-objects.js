function test(value) {
	const object = typeof value === "object" && value.$t === undefined;
	const circle = value?.$t === 1;
	const point = value?.$t === 2;
	const absent = value === undefined;
	console.log(object, circle, point, absent);
}

function data(shape) {
	return {radius: shape.radius};
}

const radius = {radius: 1.5};
const circle = {$t: 1, ...radius};
const point = {$t: 2};
test(circle);
test(point);
test(undefined);
const object = {radius: circle.radius};
const value = object;
test(value);
test({radius: circle.radius});
const result = data(circle);
test(result);
const wrapper = {inner: {radius: circle.radius}};
test(wrapper.inner);
const round = {$t: 0, radius: circle.radius};
console.log(`Other.Round { radius = ${round.radius} }`);
let scalar = 1;
const first = scalar?.$t === 2;
scalar = point;
const second = scalar?.$t === 2;
console.log(first, second);
