try {
	console.log("before");
	$stop("assertion failed", "main.fa:4:2");
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	const error = $caught.value;
	console.log("never printed");
}

function $stop(reason, place) {
	console.error(`stop: ${reason}\n  at ${place}`);
	process.exit(101);
}

function $Failure(value) {
	this.value = value;
}
