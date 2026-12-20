function parse(text) {
	if (text === "42") {
		return 42;
	}
	throw new $Failure(text);
}

function parse_or_zero(text) {
	let value;
	try {
		value = parse(text);
	} catch ($caught) {
		if (!($caught instanceof $Failure)) {
			throw $caught;
		}
		const error = $caught.value;
		value = 0;
	}
	return value;
}

console.log(parse_or_zero("42"), parse_or_zero("forty-two"));

function $Failure(value) {
	this.value = value;
}
