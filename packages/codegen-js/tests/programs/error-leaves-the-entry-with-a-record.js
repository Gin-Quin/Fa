try {
	console.log("before");
	const failure = {path: "a.txt", code: 2, reason: undefined, retries: 3};
	try {
		throw new $Failure({path: failure.path, code: failure.code, reason: failure.reason});
	} catch ($caught) {
		if (!($caught instanceof $Failure)) {
			throw $caught;
		}
		const error = $caught.value;
		throw new $Failure(error);
	}
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	const $error = $caught.value;
	console.error(`error: { path = ${$quote($error.path)}, code = ${$error.code}, reason = ${$error.reason === undefined ? "none" : $quote($error.reason)} }`);
	process.exit(1);
}

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}

function $Failure(value) {
	this.value = value;
}
