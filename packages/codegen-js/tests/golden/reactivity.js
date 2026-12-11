// helpers: FaStop, faStop, faOverflow, faCheckInteger, FaSource, faSource, faFieldSource, faReactive, faTrack, faMark, faNotify, faChanged, FaDerivedNode, faDerived, faUnsubscribe, faOutdated, faRefresh, faRead, FaWatchNode, faRunWatch, faFlush, faWatch, faDispose, faExit, faIsError, faStopMessage, faIsStackOverflow, faWriteError, faReport, faRun

const number$s = faSource();
const values$s = faSource();
const channel$s = faSource();
let channel;

function addAll(numbers, extra) {
	for (const value of extra) {
		numbers.push(value);
	}
}
function addAll$r(numbers$s, extra$s, numbers, extra) {
	for (const value of (faTrack(extra$s), extra)) {
		faChanged(numbers.push(value), numbers$s?.length(), numbers$s?.item(numbers.length - 1));
	}
}

function main() {
	const multiplier = 2;
	let number = 3;
	const multiplied = faDerived(() => {
		return faCheckInteger((faTrack(number$s), number) * multiplier, "reactivity.fa:12:22");
	});
	faWatch(() => {
		console.log(`Multiplied is ${faRead(multiplied)}`);
	});
	const $t0 = number;
	number = 5;
	if ($t0 !== number) {
		faNotify(number$s);
	}
	let values = [1, 2, 3];
	faWatch(() => {
		console.log(`Length ${(faTrack(values$s.length()), values.length)}`);
	});
	if (values.length > 0) {
		values[0] = 10;
		faNotify(values$s.position(0));
	}
	addAll$r(values$s, null, values, [4]);
	let plain = [1];
	addAll(plain, [2]);
	let counter = { label: "clicks", count: 1 };
	channel = "general";
	const subscription = faWatch(() => {
		const channel$copy = channel;
		console.log(`${(faTrack(channel$s), channel$copy)} ${(faTrack(faFieldSource(counter, "count")), counter.count)}`);
		return () => console.log(`leave ${channel$copy}`);
	});
	const $t1 = counter.count;
	counter.count = 2;
	if ($t1 !== counter.count) {
		faNotify(faFieldSource(counter, "count"));
	}
	faDispose(subscription);
}

faRun(main);
