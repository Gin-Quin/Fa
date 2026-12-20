function divide(a, b) {
	const result = [Math.floor(a / b) + 0, $floorRemainder(a, b)];
	return result;
}

function shown(pair) {
	const view = pair;
	console.log(view[0], view[1]);
}

const both = [[1, 2], [3, 4]];
const first = both[0];
console.log(first[0], first[1]);
const result = divide(17, 5);
console.log(17, 5, result[0], result[1]);
const box = {pair: both[1]};
const pair = box.pair;
shown(pair);
const six = [6, 0];
const entry = ["six", six];
console.log(entry[1][0]);

function $floorRemainder(left, right) {
	const remainder = left % right;
	if (remainder !== 0 && (remainder < 0) !== (right < 0)) {
		return remainder + right;
	}
	return remainder + 0;
}
