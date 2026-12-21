try {
	const high = "😀"[0];
	const low = "😀"[1];
	console.log(high);
	const half = {half: high};
	const pair = ["a", low];
	console.log(`${high} { half = ${$quote(half.half)} } (${$quote(pair[0])}, ${$quote(pair[1])})`);
	const template = `a${low}b`;
	console.log(template);
	console.error(low);
	const halves = [low, "😀"];
	console.error(`${template} [${halves.map(item => $quote(item)).join(", ")}]`);
	const error = `x${high}`;
	throw new $Failure(error);
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	const $error = $caught.value;
	console.error(`error: ${$error}`);
	process.exit(1);
}

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}

function $Failure(value) {
	this.value = value;
}
