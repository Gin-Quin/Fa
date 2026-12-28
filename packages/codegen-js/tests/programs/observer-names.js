const $observers = { current: undefined, pending: [], declared: 0 };

function $rerun$($change$, $depend$) {
	$read($depend$);
	console.log("runs", $change$);
	return undefined;
}

function Map$(value) {
	$dispose(value);
}

let $live$2 = false;
const $source$ = $source();
let $flush$ = 1;
const $observers$ = new $Observer();
$live$2 = true;
let deferred = 1;
try {
	deferred = 2;
	$watch($observers$, () => $rerun$($flush$, $source$));
	$change($source$);
	$flush$ = 2;
} finally {
	if (deferred > 1) $flush();
	if ($live$2) Map$($observers$);
}

function $source() {
	return { readers: undefined };
}

function $read(source) {
	const reader = $observers.current?.reader;
	if (reader === undefined || source === undefined) return;
	source.readers ??= new Map();
	$depend(reader, source);
}

function $change(source) {
	if (source?.readers !== undefined) $outdate(source);
}

function $Observer() {
	this.number = ++$observers.declared;
	this.code = undefined;
	this.freshness = "fresh";
	this.dependencies = [];
	this.cleanup = undefined;
	this.started = 0;
	this.isRunning = false;
	this.isEnded = false;
}

function $watch(observer, code) {
	observer.code = () => {
		observer.cleanup = code();
	};
	$rerun(observer);
}

function $dispose(observer) {
	observer.isEnded = true;
	if (!observer.isRunning) $release(observer);
}

function $flush() {
	const { pending } = $observers;
	let last = 0;
	let rounds = 1;
	while (pending.length > 0) {
		let next = pending.findIndex(observer => observer.number > last);
		if (next < 0) {
			next = 0;
			rounds += 1;
		}
		if (rounds > 100) {
			console.error("stop: the watch blocks keep running each other");
			process.exit(101);
		}
		const [observer] = pending.splice(next, 1);
		last = observer.number;
		$rerun(observer);
	}
}

function $depend(reader, node) {
	if (node.readers.get(reader) === reader.dependencies) return;
	node.readers.set(reader, reader.dependencies);
	reader.dependencies.push(node);
}

function $forget(node, reader) {
	node.readers.delete(reader);
}

function $outdate(node) {
	for (const reader of node.readers.keys()) {
		if (reader.freshness === "stale" || $runsFor(reader)) continue;
		reader.freshness = "stale";
		$pend(reader);
	}
}

function $runsFor(observer) {
	for (let run = $observers.current; run !== undefined; run = run.outer) {
		if (run.reader === observer) return true;
		if (run.reader === undefined && !(run.owner?.number > observer.started)) return false;
	}
	return false;
}

function $pend(observer) {
	const { pending } = $observers;
	let position = pending.length;
	while (position > 0 && pending[position - 1].number > observer.number) position -= 1;
	pending.splice(position, 0, observer);
}

function $rerun(observer) {
	$leave(observer);
	if (observer.isEnded) return;
	const { dependencies, isRunning } = observer;
	observer.dependencies = [];
	observer.freshness = "fresh";
	observer.isRunning = true;
	observer.started = $observers.declared;
	$execute(observer, observer.code, observer);
	observer.isRunning = isRunning;
	for (const node of dependencies) {
		if (node.readers.get(observer) !== observer.dependencies) $forget(node, observer);
	}
	if (observer.isEnded) $dispose(observer);
}

function $execute(owner, code, reader) {
	const run = { owner, reader, outer: $observers.current };
	$observers.current = run;
	code();
	$observers.current = run.outer;
}

function $release(observer) {
	const position = $observers.pending.indexOf(observer);
	if (position >= 0) $observers.pending.splice(position, 1);
	for (const node of observer.dependencies) $forget(node, observer);
	observer.dependencies = [];
	$leave(observer);
}

function $leave(observer) {
	const { cleanup } = observer;
	observer.cleanup = undefined;
	if (cleanup !== undefined) $execute(observer, cleanup);
}
