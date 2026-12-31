//## process
const process = {
	argv: [],
	exit(status) {
		throw new Error(`The program stopped with the status ${status}`);
	}
};
//## $event
//# An event during a turn waits for its end, so it never sees half of a change. A function that
//# gives a value answers at once, and its stop ends the page too. What the function of a property
//# gives to `set` before it returns is a change of the block that calls this function.
//#
//# A value of the page can be `null`, and an array or an object of the page stays its own. The one
//# of a class can have its fields in the class.
function $event(call) {
	return (...values) => {
		$wake(new $Task(call, values.map($received)));
		$tasks.turns();
	};
}

function $answer(call) {
	return (...values) => {
		try {
			return call(...values.map($received));
		} catch (error) {
			$tasks.isTurning = true;
			$limit(error);
		}
	};
}

function $write(run, call) {
	const later = $event(call);
	let runs = true;
	run(value => runs ? call($received(value)) : later(value));
	runs = false;
}

function $received(value) {
	if (value === null || value === undefined) return undefined;
	if (typeof value !== "object") return value;
	if (ArrayBuffer.isView(value)) return value.slice();
	if (Array.isArray(value)) return value.map($received);
	const fields = {};
	for (const name in value) {
		if (typeof value[name] !== "function") fields[name] = $received(value[name]);
	}
	return fields;
}
