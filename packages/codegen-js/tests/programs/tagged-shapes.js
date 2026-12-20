function describe(shape) {
	if (shape.$t === 0) {
		console.log(String(shape.radius));
	} else if (shape.$t === 1) {
		console.log(shape.value);
	} else {
		console.log("point");
	}
	return {...shape};
}

const circle = {$t: 0, radius: 1.5};
const label = {$t: 1, value: "north"};
const point = {$t: 2};
console.log(`Shape.Circle { radius = ${circle.radius} } Shape.Labelled(${$quote(label.value)}) Shape.Point`);
console.log(`shape: Shape.Circle { radius = ${circle.radius} }`);
console.error(`Shape.Labelled(${$quote(label.value)})`);
const first = describe(circle);
const second = describe(label);
const third = describe(point);
const object = {shape: third};
const pair = [{...first}, second];
console.log("{ shape = Shape.Point }", `(Shape.Circle { radius = ${pair[0].radius} }, Shape.Labelled(${$quote(pair[1].value)}))`);
const present = third;
const absent = undefined;
console.log(present === undefined ? "none" : "Shape.Point", absent === undefined ? "none" : "Shape.Point");
const same = first.$t === 0 && first.radius === circle.radius;
const other = first.$t === 2 ? second.$t === 2 : first.$t === 1 ? second.$t === 1 && first.value === second.value : first.$t === 0 && second.$t === 0 && first.radius === second.radius;
const different = second.$t === 2 ? third.$t !== 2 : second.$t === 1 ? third.$t !== 1 || second.value !== third.value : second.$t !== 0 || third.$t !== 0 || second.radius !== third.radius;
first.radius = 2.0;
const changed = first.$t === 0 && first.radius === circle.radius;
const unchanged = pair[0].radius === circle.radius;
console.log(same, other, different, changed, unchanged);

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
