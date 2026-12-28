const $tasks = $scheduler();

function* main() {
	let count = 0;
	const greet = greets.bind(undefined, { get value() { return count; }, set value($v) { count = $v; } }, "hello");
	try {
		const first = yield* $forward(twice, [0], greet);
		console.log(first);
		const third = $block(greet("Cleo"));
		const fourth = yield* greet("");
	} catch ($caught) {
		if (!($caught instanceof $Failure)) {
			throw $caught;
		}
		const error = $caught.value;
		console.log("caught", error);
	}
}

function* twice(greet) {
	const first = yield* greet("Ana");
	yield* $yield();
	const second = yield* greet("Bob");
	return second;
}

function* greets(count, word, name) {
	yield* $yield();
	const empty = name === "";
	if (empty) {
		throw new $Failure("refused");
	}
	count.value = count.value + 1;
	console.log(`${word} ${name}`);
	return count.value;
}

$run(main);

function $forward(invoke, positions, ...args) {
	const boundary = {};
	const mark = error => error instanceof $Failure ? { boundary, error } : error;
	const unmark = failure => failure?.boundary === boundary ? failure.error : failure;
	const guard = (call, change) => (...values) => {
		try {
			const result = call(...values);
			return result?.[Symbol.toStringTag] === "Generator" ? finish(result, change) : result;
		} catch (error) {
			throw change(error);
		}
	};
	const finish = function* (calls, change) {
		try {
			return yield* calls;
		} catch (error) {
			throw change(error);
		}
	};
	for (const i of positions) args[i] = guard(args[i], mark);
	return guard(invoke, unmark)(...args);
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

function $block(calls) {
	$tasks.blocking += 1;
	try {
		return calls.next().value;
	} finally {
		$tasks.blocking -= 1;
	}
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
				for (const cancelled of cancellations) $cancel(cancelled);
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
