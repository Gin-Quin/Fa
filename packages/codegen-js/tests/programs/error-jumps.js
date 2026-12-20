function maybe(fails) {
	if (fails) {
		throw new $Failure("failed");
	}
}

function choose(fails) {
	try {
		maybe(fails);
		return 1;
	} catch ($caught) {
		if (!($caught instanceof $Failure)) {
			throw $caught;
		}
		const error = $caught.value;
		return 2;
	}
}

console.log(choose(false), choose(true));
let round = 0;
while (true) {
	round = round + 1;
	const fails = round === 2;
	try {
		maybe(fails);
		const first = round === 1;
		if (first) {
			console.log("continue from the first block");
			continue;
		}
		console.log("break from the first block");
		break;
	} catch ($caught) {
		if (!($caught instanceof $Failure)) {
			throw $caught;
		}
		const error = $caught.value;
		console.log("continue from the handler");
		continue;
	}
}
while (true) {
	try {
		maybe(true);
	} catch ($caught) {
		if (!($caught instanceof $Failure)) {
			throw $caught;
		}
		const failure = $caught.value;
		console.log("break from the handler");
		break;
	}
}

function $Failure(value) {
	this.value = value;
}
