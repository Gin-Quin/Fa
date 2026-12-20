function check(value) {
	try {
		try {
			throw new $Failure(value);
		} catch ($caught) {
			if (!($caught instanceof $Failure)) {
				throw $caught;
			}
			const inner = $caught.value;
			console.log("inner handler:", inner);
			throw new $Failure(inner);
		}
	} catch ($caught) {
		if (!($caught instanceof $Failure)) {
			throw $caught;
		}
		const outer = $caught.value;
		console.log("outer handler:", outer);
		throw new $Failure(outer + 1);
	}
}

try {
	check(1);
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	const error = $caught.value;
	console.log("caller:", error);
}

function $Failure(value) {
	this.value = value;
}
