function parse(value) {
	if (value > 5) {
		throw new $Failure(value);
	}
	return value;
}

function load(value) {
	const $0 = parse(value);
	console.log("load parsed");
	return $0;
}

try {
	console.log("parsed", parse(7));
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	const error = $caught.value;
	console.log("parse failed with", error);
}
try {
	console.log("loaded", load(7));
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	const failure = $caught.value;
	console.log("load failed with", failure);
}
try {
	console.log("parsed", load(3));
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	const other = $caught.value;
	console.log("never printed");
}

function $Failure(value) {
	this.value = value;
}
