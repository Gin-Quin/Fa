// helpers: faReactive, faExit, faIsError, FaStop, faStopMessage, faIsStackOverflow, faWriteError, faReport, faRun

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
	} else if (step === 2) {
		return { kind: "left", count: 2 };
	} else {
		return { kind: "east", count: 3 };
	}
}

function main() {
	let $t0, $t1, $t2, $t3;
	console.log(`${typeof ($t0 = shape(0)) === "object" && "x" in $t0 && !Array.isArray($t0)} ${typeof ($t1 = move(1)) === "object" && $t1.kind === "down"} ${typeof ($t2 = move(3)) === "object" && (($t3 = $t2.kind) === "east" || $t3 === "west")}`);
}

faRun(main);
