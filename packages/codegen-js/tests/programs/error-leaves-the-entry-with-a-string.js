function save() {
	throw new $Failure("disk full");
}

try {
	console.log("before");
	save();
	console.log("never printed");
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
