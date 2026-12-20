function first() {
	console.log("first");
	return true;
}

function second() {
	console.log("second");
	return true;
}

const $0 = first();
console.log(second() === $0 && second());
