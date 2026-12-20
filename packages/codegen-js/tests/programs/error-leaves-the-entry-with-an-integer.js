try {
	console.log("before");
	throw new $Failure(-42);
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	const $error = $caught.value;
	console.error(`error: ${$error}`);
	process.exit(1);
}

function $Failure(value) {
	this.value = value;
}
