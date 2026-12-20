function fail(state) {
	throw new $Failure(`unreachable state ${state}`);
}

try {
	fail(3);
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	const error = $caught.value;
	console.log("caught:", error);
}

function $Failure(value) {
	this.value = value;
}
