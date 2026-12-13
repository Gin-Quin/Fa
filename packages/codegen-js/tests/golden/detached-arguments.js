// helpers: faFormatArray, faFormatObject, faReactive, faFlushed, faCancelSignal, faAlive, FaTask, faIsError, faSched, faEnd, faCancel, faExit, FaStop, faStopMessage, faIsStackOverflow, faWriteError, faReport, faFatal, faSettle, faRunTask, faStartCall, faStop, faCheckDetachedStart, faDetach, faLater, faMacrotask, faReady, faYield, faWhenDone, faRunAsync

const format = ($value) => faFormatObject($value, [["value", String]]);
const format$1 = ($value) => faFormatArray($value, format);
const copy$Box = ($value) => ({ value: $value.value });
const copy$Box$array = ($value) => $value.map(copy$Box);

function report(value) {
	console.log(format(value));
}

function collect(...values) {
	console.log(format$1(values));
}

async function main($task) {
	let values = [{ value: 1 }];
	faCheckDetachedStart("detached-arguments.fa:5:1");
	faDetach(faStartCall(null, report, copy$Box(values[0])));
	faCheckDetachedStart("detached-arguments.fa:6:1");
	faDetach(faStartCall(null, collect, ...copy$Box$array(values)));
	const $t0 = values[0];
	$t0.value = 2;
	faAlive(await faYield(faFlushed($task)));
}

faRunAsync(main);
