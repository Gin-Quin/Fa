const $tasks = $scheduler();

const $observers = { pending: [], declared: 0 };

function* main() {
	let $live$5 = false;
	let $live$8 = false;
	let $live$11 = false;
	let $live$14 = false;
	const first = $source();
	const second = $source();
	const absent = undefined;
	const either = $among(first, absent, second, first);
	const neither = $among(absent);
	const observer$0 = new $Observer();
	$live$5 = true;
	let deferred = 1;
	let observer$1;
	let observer$2;
	let observer$3;
	try {
		deferred = 2;
		const part$0 = $part(first, "name");
		const note$0 = note.bind(undefined, "name of the first", part$0);
		$watch(observer$0, note$0);
		observer$1 = new $Observer();
		$live$8 = true;
		deferred = 3;
		deferred = 4;
		const part$1 = second;
		const note$1 = note.bind(undefined, "second", part$1);
		$watch(observer$1, note$1);
		observer$2 = new $Observer();
		$live$11 = true;
		deferred = 5;
		deferred = 6;
		const part$2 = $part(either, "$items", 0);
		const note$2 = note.bind(undefined, "either", part$2);
		$watch(observer$2, note$2);
		observer$3 = new $Observer();
		$live$14 = true;
		deferred = 7;
		deferred = 8;
		const part$3 = neither;
		const note$3 = note.bind(undefined, "neither", part$3);
		$watch(observer$3, note$3);
		console.log("-- either");
		$change(either);
		yield* $yield();
		console.log("-- a part of either");
		$change(either, "age");
		$change(neither);
		yield* $yield();
		console.log("-- age of the first");
		$change(first, "age");
		yield* $yield();
		console.log("-- second");
		$change(second);
		yield* $yield();
	} catch (error) {
		$limit(error);
	} finally {
		if (deferred > 7) yield* $join();
		if (deferred > 6 && $live$14) end(observer$3);
		if (deferred > 5) yield* $join();
		if (deferred > 4 && $live$11) end(observer$2);
		if (deferred > 3) yield* $join();
		if (deferred > 2 && $live$8) end(observer$1);
		if (deferred > 1) yield* $join();
		if ($live$5) end(observer$0);
	}
}

function note(label, part) {
	$read(part);
	console.log(label);
	return undefined;
}

function end(value) {
	$dispose(value);
}

$run(main);

function $source() {
	return { node: undefined };
}

function $part(source, ...steps) {
	for (const step of steps) source &&= { parent: source, step };
	return source;
}

function $among(...sources) {
	sources = sources.filter(source => source !== undefined);
	const places = new Set(sources.flatMap(source => $root(source, []).places ?? [source]));
	return places.size === 0 ? $source() : { places: [...places] };
}

function $read(source, ...steps) {
	const reader = $tasks.current?.reader;
	if (reader === undefined || source === undefined) return;
	const root = $root(source, steps);
	if (root.places !== undefined) return root.places.forEach(place => $read(place));
	let node = root.node ??= $node();
	while (steps.length > 0 && node.readers.get(reader) !== reader.dependencies) {
		const step = steps.pop();
		if (!node.parts.has(step)) node.parts.set(step, $node(node, step));
		node = node.parts.get(step);
	}
	$depend(reader, node);
}

function $change(source, ...steps) {
	if (source === undefined) return;
	const root = $root(source, steps);
	if (root.places !== undefined) return root.places.forEach(place => $change(place));
	let { node } = root;
	while (node !== undefined && steps.length > 0) {
		$outdate(node);
		node = node.parts.get(steps.pop());
	}
	const changed = node === undefined ? [] : [node];
	for (const node of changed) {
		$outdate(node);
		for (const part of node.parts.values()) changed.push(part);
	}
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
	this.starter = $tasks.current;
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

function $node(parent, step) {
	return { parent, step, parts: new Map(), readers: new Map() };
}

function $root(source, steps) {
	steps.reverse();
	while (source.parent !== undefined) {
		steps.push(source.step);
		source = source.parent;
	}
	return source;
}

function $depend(reader, node) {
	if (node.readers.get(reader) === reader.dependencies) return;
	node.readers.set(reader, reader.dependencies);
	reader.dependencies.push(node);
}

function $forget(node, reader) {
	node.readers.delete(reader);
	while (node.parent !== undefined && node.readers.size + node.parts.size === 0) {
		node.parent.parts.delete(node.step);
		node = node.parent;
	}
}

function $outdate(node) {
	for (const reader of node.readers.keys()) {
		if (reader.freshness === "stale" || $runsFor(reader)) continue;
		reader.freshness = "stale";
		$pend(reader);
	}
}

function $runsFor(observer) {
	for (let run = $tasks.current; run !== undefined; run = run.outer) {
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
	const run = { owner, reader, outer: $tasks.current, starter: owner.starter, rank: 0 };
	$tasks.current = run;
	code();
	$tasks.current = run.outer;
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

function $scheduler() {
	const queue = () => {
		const ring = {};
		ring.next = ring.previous = ring;
		return ring;
	};
	return {
		ready: queue(),
		yielded: queue(),
		sleeping: queue(),
		cancellations: [],
		current: undefined,
		blocking: 0,
		detached: 0,
		ends: 0,
		turnStart: 0,
		onJoined: undefined,
		isClosing: false
	};
}

function $Task(run, inputs, starter, destroy, abandon) {
	this.inputs = inputs;
	this.starter = starter;
	if (starter !== undefined) $livingStarter(starter);
	this.destroy = destroy;
	this.abandon = abandon;
	this.calls = $firstTurn(this, run);
	this.outer = undefined;
	this.running = false;
	this.value = undefined;
	this.rank = undefined;
	this.failed = false;
	this.cancelled = false;
	this.taken = false;
	this.onEnd = undefined;
	this.next = this.previous = this;
}

function* $firstTurn(task, run) {
	const inputs = task.inputs;
	task.inputs = undefined;
	return run[Symbol.toStringTag] === "GeneratorFunction" ? yield* run(...inputs) : run(...inputs);
}

function $insert(task, next) {
	task.next = next;
	task.previous = next.previous;
	task.next.previous = task.previous.next = task;
}

function $remove(task) {
	task.next.previous = task.previous;
	task.previous.next = task.next;
	task.next = task.previous = task;
}

function $wake(task) {
	if (task.next === task) $insert(task, $tasks.ready);
}

function $begin(task) {
	if ($tasks.blocking) $advance(task);
	else $wake(task);
}

function $enter(task, run) {
	$remove(task);
	task.outer = $tasks.current;
	task.running = true;
	$tasks.current = task;
	try {
		return run();
	} finally {
		$tasks.current = task.outer;
		task.running = false;
	}
}

function $advance(task) {
	try {
		const turn = $enter(task, () => task.calls.next());
		if (turn.done) $end(task, turn.value);
	} catch (error) {
		if (!(error instanceof $Failure)) throw error;
		task.failed = true;
		$end(task, error);
	}
}

function $end(task, value) {
	task.value = value;
	task.rank = $tasks.ends++;
	task.onEnd?.();
}

function $cancel(task) {
	if (task.rank === undefined) {
		if ($runs(task)) {
			$tasks.cancellations.push(task);
			return;
		}
		$enter(task, () => task.inputs ? task.abandon?.(...task.inputs) : task.calls.return());
		task.cancelled = true;
		$end(task);
	} else if (!task.cancelled && !task.taken) {
		const value = task.value;
		task.value = undefined;
		task.cancelled = true;
		if (!task.failed) task.destroy?.(value);
		task.onEnd?.();
	}
}

function $livingStarter(task) {
	while (task.starter !== undefined && task.starter.rank !== undefined) task.starter = task.starter.starter;
	return task.starter;
}

function $runs(task) {
	if (task.running) return true;
	for (let running = $tasks.current; running; running = running.outer) {
		let starter = $livingStarter(running);
		while (starter !== undefined && !starter.running) {
			if (starter === task) return true;
			starter = $livingStarter(starter);
		}
	}
	return false;
}

function $start(run, inputs, destroy, abandon) {
	const task = new $Task(run, inputs, $tasks.current, destroy, abandon);
	$begin(task);
	return task;
}

function* $yield() {
	if ($tasks.blocking) return;
	$insert($tasks.current, $tasks.yielded);
	yield;
}

function* $join() {
	$flush();
	const task = $tasks.current;
	while ($tasks.detached > 0) {
		$tasks.onJoined = () => $wake(task);
		yield;
		$tasks.onJoined = undefined;
	}
	$tasks.isClosing = true;
}

function $run(entry, finish) {
	const { ready, yielded, sleeping, cancellations } = $tasks;
	let readyTurns = 0;
	const next = () => {
		$tasks.turnStart = performance.now();
		while (sleeping.next !== sleeping && sleeping.next.wakeTime <= $tasks.turnStart) {
			const task = sleeping.next;
			$remove(task);
			$wake(task);
		}
		const waits = yielded.next !== yielded;
		if (ready.next === ready || waits && readyTurns === 16) {
			readyTurns = 0;
			return waits ? yielded.next : undefined;
		}
		readyTurns = waits ? readyTurns + 1 : 0;
		return ready.next;
	};
	const turns = () => {
		try {
			while (root.rank === undefined) {
				const task = next();
				if (task === undefined) {
					const delay = Math.ceil(sleeping.next.wakeTime - $tasks.turnStart);
					setTimeout(turns, Math.min(delay, 2 ** 31 - 1));
					return;
				}
				$advance(task);
				$flush();
				for (const cancelled of cancellations) {
					$cancel(cancelled);
					$flush();
				}
				cancellations.length = 0;
			}
			finish?.(root);
		} catch (error) {
			$limit(error);
		}
	};
	const root = $start(entry, []);
	turns();
}

function $Failure(value) {
	this.value = value;
}

function $limit(error) {
	if (!(error instanceof RangeError)) {
		throw error;
	}
	switch (error.message) {
		case "Maximum call stack size exceeded.":
		case "Maximum call stack size exceeded":
			console.error("stop: stack overflow");
			break;
		case "Out of memory":
		case "Out of memory: BigInt generated from this operation is too big":
		case "Maximum BigInt size exceeded":
		case "Invalid string length":
			console.error("stop: out of memory");
			break;
		default:
			throw error;
	}
	process.exit(101);
}
