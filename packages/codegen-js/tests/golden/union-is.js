// helpers: faExit, FaStop, faStopMessage, faIsStackOverflow, faWriteError, faIsError, faReport, faRun

function shape(step) {
	if (step === 0) {
		return { x: 1, label: "p" };
	} else if (step === 1) {
		return { radius: 2, label: "c" };
	} else if (step === 2) {
		return { side: 3, label: "s" };
	} else {
		return [step];
	}
}

function move(step) {
	if (step === 0) {
		return { kind: "up", count: 0 };
	} else if (step === 1) {
		return { kind: "down", count: 1 };
	} else {
		return { kind: "left", count: 2 };
	}
}

function main() {
	let $t0, $t1;
	console.log(`${typeof ($t0 = shape(0)) === "object" && "x" in $t0 && !Array.isArray($t0)} ${typeof ($t1 = move(1)) === "object" && $t1.kind === "down"}`);
}

faRun(main);
