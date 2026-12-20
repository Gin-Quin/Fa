function fail(code) {
	console.error("failed with", code);
	$stop("assertion failed", "main.fa:2:2");
}

function digit(value) {
	const $0 = value < 0;
	let checked;
	if ($0) {
		fail(value);
	} else {
		checked = value;
	}
	return checked + 1;
}

console.log(digit(1));
fail(7);

function $stop(reason, place) {
	console.error(`stop: ${reason}\n  at ${place}`);
	process.exit(101);
}
