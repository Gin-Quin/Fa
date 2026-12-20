function fail() {
	throw new $Failure("failed");
}

let total = 0;
const state = {count: 0};
try {
	total = 1;
	state.count = 1;
	total = 2;
	state.count = 2;
	fail();
	total = 10;
	state.count = 10;
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	const error = $caught.value;
	console.log("in the handler:", total, `{ count = ${state.count} }`);
	total = 3;
	state.count = 3;
}
console.log("after:", total, `{ count = ${state.count} }`);

function $Failure(value) {
	this.value = value;
}
