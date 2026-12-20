try {
	throw new $Failure(1);
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	console.log("ignored");
}
try {
	throw new $Failure(2);
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	const error = $caught.value;
	console.log("caught", error);
}

function $Failure(value) {
	this.value = value;
}
