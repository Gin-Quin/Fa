// helpers: faQuote, faFormatError, FaError, faCaught, FaStop, faStop, faOverflow, faCheckInteger, faFormatArray, faReactive, faFlushed, faUtf8Encoder, faIsBytes, faSharedText, faUtf8Decoder, faSharedParse, faSharedHandle, faNeedSharedMemory, FaChannel, faSched, faCancelSignal, faAlive, faLater, faMacrotask, faCoop, faEnd, faCancel, faDrop, FaTask, faIsError, faExit, faStopMessage, faIsStackOverflow, faWriteError, faReport, faFatal, faSettle, faRunTask, faStart, faCheckDetachedStart, faDetach, faReady, faWhenDone, Cancelled, faResult, faJoin, faCombine, faYield, faSleep, faSleepSync, ChannelClosed, faRemove, faWaitShared, faSend, faWaiting, faReceive, faRunAsync, faBeginModuleCleanup, faWaitDetached, faReceiveNow, faSendNow

const format = ($value) => faFormatArray($value, String);

async function pause___async($task, milliseconds) {
	await faSleep($task, faFlushed(milliseconds));
	return milliseconds;
}
function pause___sync(milliseconds) {
	faSleepSync(milliseconds);
	return milliseconds;
}

async function drain($task, channel) {
	let $t0;
	let total = 0;
	while (true) {
		const value = ($t0 = faReceiveNow(faFlushed(channel))) !== faWaiting ? $t0 : await faReceive($task, channel, "tasks.fa:15:20");
		if (value === undefined) break;
		if (--faSched.n < 0) await faCoop($task);
		total = faCheckInteger(total + value, "tasks.fa:16:3");
	}
	return total;
}

function blocking() {
	return pause___sync(1);
}

async function main($task) {
	let channel = new FaChannel(2);
	const draining = faStart($task, drain, channel);
	try {
		for (let value = 1; value <= 3; value++) {
			if (--faSched.n < 0) await faCoop($task);
			try {
				const $t0 = channel;
				const $t1 = value;
				faSendNow($t0, faFlushed($t1)) || await faSend($task, $t0, $t1, "tasks.fa:26:2");
			} catch ($e) {
				const error = faCaught($e);
				break;
			}
		}
		channel.close();
		console.log(String(await faJoin($task, faFlushed(draining))));
		console.log(String(faCheckInteger(await pause___async($task, 2) + blocking(), "tasks.fa:30:13")));
		const both = await faJoin($task, faFlushed(faCombine($task, [faStart(null, pause___async, 3), faStart(null, pause___async, 4)], 0)));
		console.log(format(both));
		faCheckDetachedStart("tasks.fa:33:1");
		faDetach(faStart(null, async ($task) => {
			faAlive(await faYield(faFlushed($task)));
			console.log("detached");
		}));
	} finally { while (!faBeginModuleCleanup()) await faWaitDetached(); faDrop(draining); }
}

faRunAsync(main);
