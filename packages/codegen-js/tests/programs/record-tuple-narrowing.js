const point = {y: 3, x: 2};
const entry = [1, point];
const copy = [entry[0], {x: entry[1].x}];
let same = copy[0] === entry[0] && copy[1].x === entry[1].x;
console.log(same, `(${copy[0]}, { x = ${copy[1].x} })`);
copy[1].x = 4;
same = copy[0] === entry[0] && copy[1].x === entry[1].x;
console.log(same, entry[1].x, copy[1].x);
