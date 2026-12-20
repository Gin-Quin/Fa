try {
	console.log("before");
	throw new $Failure("empty");
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	const error = $caught.value;
	console.log("caught:", error);
}
console.log("after");

function $Failure(value) {
	this.value = value;
}
