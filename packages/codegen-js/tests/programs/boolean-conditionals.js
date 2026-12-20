function isRed(color) {
	return color === 0;
}

function notBelow(value) {
	return !(value < 1.0);
}

console.log(isRed(0), isRed(1), notBelow(NaN), notBelow(0.0));
