function integers(left, right, value) {
	const same = left === right;
	const different = left !== right;
	const left_none = left === undefined;
	const right_present = undefined !== right;
	const left_value = left === value;
	const value_none = value === undefined;
	console.log(same, different, left_none, right_present, left_value, value_none);
}

function floats(left, right, value) {
	const same = left === right;
	const different = left !== right;
	const left_none = left === undefined;
	const right_present = undefined !== right;
	const left_value = value === left;
	const value_none = undefined === value;
	console.log(same, different, left_none, right_present, left_value, value_none);
}

function booleans(left, right, value) {
	const same = left === right;
	const different = left !== right;
	const left_none = left === undefined;
	const right_present = undefined !== right;
	const left_value = left === value;
	const value_none = value !== undefined;
	console.log(same, different, left_none, right_present, left_value, value_none);
}

function strings(left, right, value) {
	const same = left === right;
	const different = left !== right;
	const left_none = left === undefined;
	const right_present = undefined !== right;
	const left_value = left === value;
	const value_none = value === undefined;
	console.log(same, different, left_none, right_present, left_value, value_none);
}

integers(undefined, undefined, 1);
integers(undefined, 3, 3);
integers(3, undefined, 3);
integers(3, 3, 4);
integers(3, 4, 3);
floats(0.0, -0.0, -0.0);
floats(undefined, undefined, NaN);
floats(NaN, undefined, NaN);
floats(NaN, NaN, 1.0);
booleans(true, true, true);
booleans(undefined, undefined, false);
booleans(undefined, false, true);
booleans(false, false, true);
booleans(false, true, false);
strings(undefined, undefined, "");
strings("%s", undefined, "%s");
strings("a", "a", "b");
strings("a", "b", "a");
const both_none = undefined === undefined;
const different_none = undefined !== undefined;
console.log(both_none, different_none);
