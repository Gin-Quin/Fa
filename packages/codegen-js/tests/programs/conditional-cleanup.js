function run(fail) {
	let $live$1 = false;
	let $live$2 = false;
	let first = 42;
	$live$1 = true;
	let second = undefined;
	$live$2 = true;
	try {
		if (fail) {
			$live$1 = false;
			$live$2 = false;
			disposeBoth(first, second);
		}
	} catch ($caught) {
		if (!($caught instanceof $Failure)) {
			throw $caught;
		}
		const error = $caught.value;
		console.log("caught", error);
	}
	if ($live$1) {
		dispose(first);
		first = undefined;
	}
	$live$1 = false;
	if ($live$2) {
		dispose(second);
		second = undefined;
	}
	$live$2 = false;
	first = 9;
	$live$1 = true;
	if ($live$1) {
		dispose(first);
		first = undefined;
	}
	$live$1 = false;
}

function disposeBoth(left, right) {
	dispose(left);
	left = undefined;
	dispose(right);
	right = undefined;
	throw new $Failure("failure");
}

function dispose(value) {
	console.log("dispose", value ?? "none");
}

run(true);
run(false);

function $Failure(value) {
	this.value = value;
}
