function f(value) {
	console.log("f", value);
	return value;
}

function g(value) {
	console.log("g", value);
	return value;
}

console.log(f(2) + (g(3) * 4 + 0));
