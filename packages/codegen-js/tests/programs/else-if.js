function describe(size) {
	if (size < 10) {
		return "small";
	} else if (size < 100) {
		return "medium";
	} else {
		return "large";
	}
}

console.log(describe(1));
console.log(describe(50));
console.log(describe(500));
