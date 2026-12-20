function read(path) {
	const failure = {path, code: 2, retries: 0};
	throw new $Failure(failure);
}

try {
	const text = read("a.txt");
	console.log(text);
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	const error = $caught.value;
	console.log(`cannot read ${error.path} (code ${error.code})`);
	console.log(`{ path = ${$quote(error.path)}, code = ${error.code} }`);
}

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}

function $Failure(value) {
	this.value = value;
}
