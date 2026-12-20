function compare(a, b, point) {
	const same = a === undefined ? b === undefined : b !== undefined && a.x === b.x && a.y === b.y;
	const different = a === undefined ? b !== undefined : b === undefined || a.x !== b.x || a.y !== b.y;
	const matches = a !== undefined && a.x === point.x && a.y === point.y;
	const differs = a === undefined || point.x !== a.x || point.y !== a.y;
	const missing = undefined === a;
	console.log(same, different, matches, differs, missing);
}

const point = {x: 1, y: undefined};
const other = {x: 1, y: undefined};
compare(undefined, undefined, point);
compare(point, undefined, point);
compare(undefined, point, point);
compare(point, other, point);
other.y = "none";
compare(point, other, point);
const a = {point: {...point}, open: true};
const b = {point: undefined, open: true};
let same = (a.point === undefined ? b.point === undefined : b.point !== undefined && a.point.x === b.point.x && a.point.y === b.point.y) && a.open === b.open;
let different = (a.point === undefined ? b.point !== undefined : b.point === undefined || a.point.x !== b.point.x || a.point.y !== b.point.y) || a.open !== b.open;
console.log(same, different);
a.point = undefined;
same = (a.point === undefined ? b.point === undefined : b.point !== undefined && a.point.x === b.point.x && a.point.y === b.point.y) && a.open === b.open;
different = (a.point === undefined ? b.point !== undefined : b.point === undefined || a.point.x !== b.point.x || a.point.y !== b.point.y) || a.open !== b.open;
console.log(same, different);
same = point === undefined;
different = undefined !== point;
console.log(same, different);
