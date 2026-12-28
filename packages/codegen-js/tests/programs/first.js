const $tasks = $scheduler();

function* main() {
	const tasks = [];
	const a = $start(after, [3, 10, false]);
	tasks.push(a);
	const b = $start(after, [1, 20, false]);
	tasks.push(b);
	const c = $start(after, [2, 30, true]);
	tasks.push(c);
	const first = yield* $first(tasks);
	console.log(first);
	try {
		const value = $result(tasks[first]);
		console.log(value);
	} catch ($caught) {
		if (!($caught instanceof $Failure)) {
			throw $caught;
		}
		const error = $caught.value;
		console.log(error);
	}
	const failed = yield* $firstFailed(tasks);
	console.log(failed);
	try {
		const other = $result(tasks[failed]);
		console.log(other);
	} catch ($caught) {
		if (!($caught instanceof $Failure)) {
			throw $caught;
		}
		const error$1 = $caught.value;
		console.log(error$1);
	}
	$cancel(tasks[0]);
	const cancelled = yield* $firstFailed(tasks);
	console.log(cancelled);
	const fine = [];
	const none_failed = yield* $firstFailed(fine);
	console.log(none_failed);
	const d = $start(after, [2, 1, false]);
	fine.push(d);
	const e = $start(after, [1, 2, false]);
	fine.push(e);
	const still = yield* $firstFailed(fine);
	console.log(still);
	const ended = yield* $first(fine);
	console.log(ended);
}

function* after(turns, value, fails) {
	let left = turns;
	while (true) {
		const over = left === 0;
		if (over) {
			break;
		}
		yield* $yield();
		left = left - 1;
	}
	if (fails) {
		throw new $Failure("failed");
	}
	return value;
}

$run(main);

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

function $result(task) {
	const value = task.value;
	task.value = undefined;
	task.taken = true;
	if (task.failed) throw value;
	return value;
}

function* $waitFor(tasks, decides) {
	if ($tasks.blocking) {
		console.error("stop: a blocking call waits for a task that cannot run");
		process.exit(101);
	}
	const waiter = $tasks.current;
	for (const task of tasks) {
		task.onEnd = () => {
			if (decides(task)) $wake(waiter);
		};
	}
	try {
		yield;
	} finally {
		for (const task of tasks) task.onEnd = undefined;
	}
}

function* $first(tasks) {
	const ended = task => task.rank !== undefined;
	if (!tasks.some(ended)) yield* $waitFor(tasks, ended);
	return $earliest(tasks, ended);
}

function* $firstFailed(tasks) {
	const lost = task => task.failed || task.cancelled;
	let running = tasks.filter(task => task.rank === undefined).length;
	if (running > 0 && !tasks.some(lost)) {
		yield* $waitFor(tasks, task => lost(task) || --running === 0);
	}
	return $earliest(tasks, lost);
}

function $earliest(tasks, matches) {
	let first = -1;
	tasks.forEach((task, index) => {
		if (matches(task) && (first < 0 || task.rank < tasks[first].rank)) first = index;
	});
	return first;
}

function* $yield() {
	if ($tasks.blocking) return;
	$insert($tasks.current, $tasks.yielded);
	yield;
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
