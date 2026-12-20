function f(value) {
	console.log("f", value);
	return value;
}

function g(value) {
	console.log("g", value);
	return value;
}

const $0 = f(1);
console.log(g(2) - $0);
