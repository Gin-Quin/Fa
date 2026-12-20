function accumulate(start, step) {
	let total = start;
	let count = 0;
	while (count < 10) {
		total = total + step;
		count = count + 1;
	}
	return total;
}

console.log(String(accumulate(0.0, 0.1)));
