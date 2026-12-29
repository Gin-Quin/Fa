const $observers = { current: undefined, pending: [], declared: 0 };

function compute(count, $count, double) {
	$read($count);
	const $0 = $multiply(count, 2, "integer overflow", "counter.fa:3:12");
	const $1 = double.value.value !== $0;
	double.value.value = $0;
	return $1;
}

function show(count, $count, double) {
	$read($count);
	$refresh(double.observer);
	console.log(count, "doubles to", double.value ?? "none");
	return undefined;
}

function end_derived(value) {
	$dispose(value.observer);
}

function end(value) {
	$dispose(value);
}

let $live$3 = false;
let $live$6 = false;
const $count = $source();
let count = 1;
let double = {value: undefined, observer: new $Observer()};
$live$3 = true;
let deferred = 1;
let log;
try {
	$derive(double.observer, () => compute(count, $count, { get value() { return double; }, set value($v) { double = $v; } }));
	log = new $Observer();
	$live$6 = true;
	deferred = 2;
	deferred = 3;
	$watch(log, () => show(count, $count, double));
	console.log("changes");
	$change($count);
	count = 2;
	$change($count);
	count = $add(count, 1, "integer overflow", "counter.fa:7:2");
} finally {
	if (deferred > 2) $flush();
	if (deferred > 1 && $live$6) end(log);
	if ($live$3) end_derived(double);
}

function $add(left, right, type, place) {
	const result = left + right;
	if (!Number.isSafeInteger(result)) {
		$overflow(BigInt(left) + BigInt(right), type, place);
	}
	return result;
}

function $multiply(left, right, type, place) {
	const result = left * right + 0;
	if (!Number.isSafeInteger(result)) {
		$overflow(BigInt(left) * BigInt(right), type, place);
	}
	return result;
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
	this.readers = undefined;
	this.isSilent = false;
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

function $derive(observer, code) {
	observer.code = () => {
		if (code()) $outdate(observer);
	};
	observer.readers = new Map();
	observer.freshness = "stale";
}

function $refresh(observer) {
	$update(observer);
	const reader = $observers.current?.reader;
	if (reader !== undefined) $depend(reader, observer);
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
		$update(observer);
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
	const outdated = [node];
	let isSilent = false;
	for (const { readers } of outdated) {
		for (const reader of readers.keys()) {
			if ($runsFor(reader)) {
				isSilent = true;
				continue;
			}
			const wasFresh = reader.freshness === "fresh";
			if (readers === node.readers) reader.freshness = "stale";
			else if (wasFresh) reader.freshness = "doubtful";
			if (!wasFresh && !reader.isSilent) continue;
			reader.isSilent = false;
			if (reader.readers !== undefined) outdated.push(reader);
			else $pend(reader);
		}
	}
	if (isSilent) for (const derived of outdated.slice(1)) derived.isSilent = true;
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

function $update(observer) {
	const checks = [{ observer, next: 0 }];
	while (checks.length > 0) {
		const check = checks.at(-1);
		const { observer } = check;
		if (observer.freshness !== "doubtful") {
			checks.pop();
			if (observer.freshness === "stale") $rerun(observer);
		} else if (check.next < observer.dependencies.length) {
			checks.push({ observer: observer.dependencies[check.next++], next: 0 });
		} else {
			observer.freshness = "fresh";
		}
	}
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
	if (observer.readers !== undefined) $bequeath(observer);
	for (const node of observer.dependencies) $forget(node, observer);
	observer.dependencies = [];
	$leave(observer);
}

function $bequeath(derived) {
	if (derived.freshness !== "fresh") $outdate(derived);
	for (const reader of derived.readers.keys()) {
		const position = reader.dependencies.indexOf(derived);
		if (position < 0) continue;
		const [, ...later] = reader.dependencies.splice(position);
		for (const node of later) node.readers.delete(reader);
		for (const node of derived.dependencies) $depend(reader, node);
		for (const node of later) $depend(reader, node);
	}
}

function $leave(observer) {
	const { cleanup } = observer;
	observer.cleanup = undefined;
	if (cleanup !== undefined) $execute(observer, cleanup);
}

function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\n  at ${place}`);
	process.exit(101);
}
