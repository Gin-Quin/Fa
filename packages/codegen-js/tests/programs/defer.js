function end(item) {
	console.log("end", item);
}

let $live$0 = false;
let $live$1 = false;
let first = 1;
$live$0 = true;
try {
	try {
		const second = 2;
		$live$1 = true;
		try {
			throw new $Failure("failed");
		} finally {
			if ($live$1) end(second);
		}
	} catch ($caught) {
		if (!($caught instanceof $Failure)) {
			throw $caught;
		}
		const error = $caught.value;
		console.log(error);
	}
	if ($live$0) {
		end(first);
		first = undefined;
	}
	$live$0 = false;
	first = 3;
	$live$0 = true;
} finally {
	if ($live$0) end(first);
}

function $Failure(value) {
	this.value = value;
}
