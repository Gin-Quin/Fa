//## $source
//# A source has nothing until someone reads it. With parts it is the root of a tree of nodes, made
//# from the readers of the parts, and a handle on a part is a path to follow from this root.
function $source() {
[parts]	return { node: undefined };
[no parts]	return { readers: undefined };
}
//## $part
function $part(source, ...steps) {
	for (const step of steps) source &&= { parent: source, step };
	return source;
}
//## $among
//# The sources of `places` are never of this kind themselves.
function $among(...sources) {
	sources = sources.filter(source => source !== undefined);
	const places = new Set(sources.flatMap(source => $root(source, []).places ?? [source]));
	return places.size === 0 ? $source() : { places: [...places] };
}
//## $key
//# The same item can be written with a number or with a bigint, which a map tells apart.
function $key(position) {
	const number = Number(position);
	return Number.isSafeInteger(number) ? number : position;
}
//## $read
//# Who read the whole does not depend on a part too.
[parts]function $read(source, ...steps) {
[no parts]function $read(source) {
	const reader = $observers.current?.reader;
	if (reader === undefined || source === undefined) return;
[parts]	const root = $root(source, steps);
[among]	if (root.places !== undefined) return root.places.forEach(place => $read(place));
[parts]	let node = root.node ??= $node();
[parts]	while (steps.length > 0 && node.readers.get(reader) !== reader.dependencies) {
[parts]		const step = steps.pop();
[parts]		if (!node.parts.has(step)) node.parts.set(step, $node(node, step));
[parts]		node = node.parts.get(step);
[parts]	}
[parts]	$depend(reader, node);
[no parts]	source.readers ??= new Map();
[no parts]	$depend(reader, source);
}
//## $change
[parts]function $change(source, ...steps) {
[no parts]function $change(source) {
[parts]	if (source === undefined) return;
[parts][no among]	let { node } = $root(source, steps);
[among]	const root = $root(source, steps);
[among]	if (root.places !== undefined) return root.places.forEach(place => $change(place));
[among]	let { node } = root;
[parts]	while (node !== undefined && steps.length > 0) {
[parts]		$outdate(node);
[parts]		node = node.parts.get(steps.pop());
[parts]	}
[parts]	const changed = node === undefined ? [] : [node];
[parts]	for (const node of changed) {
[parts]		$outdate(node);
[parts]		for (const part of node.parts.values()) changed.push(part);
[parts]	}
[no parts]	if (source?.readers !== undefined) $outdate(source);
}
//## $node
function $node(parent, step) {
	return { parent, step, parts: new Map(), readers: new Map() };
}
//## $root
//# Gives the source of the whole, and leaves in `steps` the way from there, the first step at the
//# end.
function $root(source, steps) {
	steps.reverse();
	while (source.parent !== undefined) {
		steps.push(source.step);
		source = source.parent;
	}
	return source;
}
//## $Observer
function $Observer() {
[watch]	this.number = ++$observers.declared;
	this.code = undefined;
	this.freshness = "fresh";
	this.dependencies = [];
[derived]	this.readers = undefined;
[derived]	this.isSilent = false;
[watch]	this.cleanup = undefined;
[watch]	this.started = 0;
	this.isRunning = false;
	this.isEnded = false;
[tasks]	this.starter = $tasks.current;
[detached]	this.tasks = [];
}
//## $isObserver
function $isObserver(value) {
	return value instanceof $Observer;
}
//## $watch
function $watch(observer, code) {
	observer.code = () => {
		observer.cleanup = code();
	};
	$rerun(observer);
}
//## $derive
function $derive(observer, code) {
	observer.code = () => {
		if (code()) $outdate(observer);
	};
	observer.readers = new Map();
	observer.freshness = "stale";
}
//## $refresh
function $refresh(observer) {
	$update(observer);
	const reader = $observers.current?.reader;
	if (reader !== undefined) $depend(reader, observer);
}
//## $dispose
function $dispose(observer) {
	observer.isEnded = true;
	if (!observer.isRunning) $release(observer);
}
//## $look
//# The contents stay here until the worker has a lane.
function $look(worker, name) {
[observers]	const sources = worker.sources ??= new Map();
[observers]	if (!sources.has(name)) sources.set(name, $source());
[observers]	$read(sources.get(name));
	return (worker.shown ?? worker.contents)[name];
}
//## $flush
//# Each round goes from the first declared block to the last.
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
[derived]		$update(observer);
[no derived]		$rerun(observer);
	}
}
//## $depend
//# Each run has its own array of dependencies, so the array also says in which run a reader read.
function $depend(reader, node) {
	if (node.readers.get(reader) === reader.dependencies) return;
	node.readers.set(reader, reader.dependencies);
	reader.dependencies.push(node);
}
//## $forget
function $forget(node, reader) {
	node.readers.delete(reader);
[parts]	while (node.parent !== undefined && node.readers.size + node.parts.size === 0) {
[parts]		node.parent.parts.delete(node.step);
[parts]		node = node.parent;
[parts]	}
}
//## $outdate
//# What reads a derived value out of date is doubtful until this one has run again. A run that puts a
//# derived value out of date is told nothing, so this value stays silent: the next change tells it.
function $outdate(node) {
[no derived]	for (const reader of node.readers.keys()) {
[no derived]		if (reader.freshness === "stale" || $runsFor(reader)) continue;
[no derived]		reader.freshness = "stale";
[no derived]		$pend(reader);
[no derived]	}
[derived]	const outdated = [node];
[derived]	let isSilent = false;
[derived]	for (const { readers } of outdated) {
[derived]		for (const reader of readers.keys()) {
[derived]			if ($runsFor(reader)) {
[derived]				isSilent = true;
[derived]				continue;
[derived]			}
[derived]			const wasFresh = reader.freshness === "fresh";
[derived]			if (readers === node.readers) reader.freshness = "stale";
[derived]			else if (wasFresh) reader.freshness = "doubtful";
[derived]			if (!wasFresh && !reader.isSilent) continue;
[derived]			reader.isSilent = false;
[derived]			if (reader.readers !== undefined) outdated.push(reader);
[derived][watch]			else $pend(reader);
[derived]		}
[derived]	}
[derived]	if (isSilent) for (const derived of outdated.slice(1)) derived.isSilent = true;
}
//## $runsFor
//# Whether the code that runs now is part of the run of the observer. A cleanup function is part of
//# the run that declared its observer, and the turn of a task is part of none.
function $runsFor(observer) {
	for (let run = $observers.current; run !== undefined; run = run.outer) {
		if (run.reader === observer) return true;
[no watch]		if (run.reader === undefined) return false;
[watch]		if (run.reader === undefined && !(run.owner?.number > observer.started)) return false;
	}
	return false;
}
//## $pend
function $pend(observer) {
	const { pending } = $observers;
	let position = pending.length;
	while (position > 0 && pending[position - 1].number > observer.number) position -= 1;
	pending.splice(position, 0, observer);
}
//## $update
//# A doubtful observer first brings up to date what it read, in this order. A source is neither
//# doubtful nor stale.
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
//## $rerun
function $rerun(observer) {
[left]	$leave(observer);
[left]	if (observer.isEnded) return;
	const { dependencies, isRunning } = observer;
	observer.dependencies = [];
	observer.freshness = "fresh";
	observer.isRunning = true;
[watch]	observer.started = $observers.declared;
	$execute(observer, observer.code, observer);
	observer.isRunning = isRunning;
	for (const node of dependencies) {
		if (node.readers.get(observer) !== observer.dependencies) $forget(node, observer);
	}
	if (observer.isEnded) $dispose(observer);
}
//## $execute
//# The run stands for a task that never ends: its starter is the task that declared the observer.
function $execute(owner, code, reader) {
[no tasks]	const run = { owner, reader, outer: $observers.current };
[tasks]	const run = { owner, reader, outer: $observers.current, starter: owner.starter, rank: 0 };
	$observers.current = run;
	code();
	$observers.current = run.outer;
}
//## $release
function $release(observer) {
[watch]	const position = $observers.pending.indexOf(observer);
[watch]	if (position >= 0) $observers.pending.splice(position, 1);
[derived]	if (observer.readers !== undefined) $bequeath(observer);
	for (const node of observer.dependencies) $forget(node, observer);
	observer.dependencies = [];
[left]	$leave(observer);
}
//## $bequeath
//# Who read the derived value takes over what this one read, at the same place in the order of the
//# reads.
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
//## $leave
//# The cleanup function can end its own observer: the tasks still wait for the end of this function.
function $leave(observer) {
[detached]	const tasks = observer.tasks.splice(0);
[watch]	const { cleanup } = observer;
[watch]	observer.cleanup = undefined;
[watch]	if (cleanup !== undefined) $execute(observer, cleanup);
[detached]	for (const task of tasks) $cancel(task);
}
