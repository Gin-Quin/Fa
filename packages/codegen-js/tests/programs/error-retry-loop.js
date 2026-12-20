function connect(attempt) {
	if (attempt < 3) {
		throw new $Failure("busy");
	}
	return attempt;
}

let attempt = 0;
let connected;
while (true) {
	attempt = attempt + 1;
	try {
		connected = connect(attempt);
		break;
	} catch ($caught) {
		if (!($caught instanceof $Failure)) {
			throw $caught;
		}
		const error = $caught.value;
		console.log("attempt", attempt, "failed:", error);
	}
}
console.log("connected on attempt", connected);

function $Failure(value) {
	this.value = value;
}
