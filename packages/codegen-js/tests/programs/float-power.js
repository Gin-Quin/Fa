function show(base, exponent) {
	const result = Math.pow(base, exponent);
	console.log(String(result));
}

show(2.0, 10.0);
show(0.5, 3.0);
show(2.0, -1.0);
show(4.0, 0.5);
show(10.0, 2.0);
show(-2.0, 3.0);
show(1.0, NaN);
show(-1.0, Infinity);
show(1.0, -Infinity);
show(NaN, 0.0);
show(NaN, -0.0);
show(0.0, -1.0);
show(-0.0, -1.0);
show(-0.0, -2.0);
show(-8.0, 0.3333333333333333);
show(Infinity, -1.0);
show(-Infinity, 3.0);
show(0.5, Infinity);
show(2.0, -Infinity);
const half = Math.pow(0.25, 0.5);
const inverse = Math.pow(2.0, -2.0);
console.log(String(half), String(inverse));
