function show(point) {
	console.log(point.x);
}

function identity(point) {
	return {...point};
}

function shifted(point) {
	const next = {...point};
	next.x = next.x + 1;
	return {...next};
}

const source = {x: 1};
show(source);
const same = identity(source);
const next = shifted(source);
source.x = 2;
same.x = 3;
next.x = 4;
console.log(source.x, same.x, next.x);
const pair = {left: {x: 5}, right: shifted(source)};
console.log(pair.left.x, pair.right.x);
