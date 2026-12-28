const $tasks = $scheduler();

function* main() {
	let $live$0 = false;
	let deferred = 1;
	let name;
	try {
		name = "resource";
		$live$0 = true;
		deferred = 2;
		deferred = 3;
		$detach(work, []);
		yield* $sleep(0);
		throw new $Failure("lost");
	} catch (error) {
		$limit(error);
	} finally {
		if (deferred > 2) yield* $join();
		if (deferred > 1 && $live$0) close(name);
		yield* $join();
	}
}

function* work() {
	yield* $sleep(5);
	console.log("works");
}

function close(name) {
	console.log("close");
}

$run(main, task => {
	try {
		$result(task);
	} catch ($caught) {
		if (!($caught instanceof $Failure)) {
			throw $caught;
		}
		const $error = $caught.value;
		console.error(`error: ${$error}`);
		process.exit(1);
	}
});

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

function $detach(run, inputs) {
	const task = new $Task(run, inputs);
	task.onEnd = () => {
		$tasks.detached -= 1;
		if ($tasks.detached === 0) $tasks.onJoined?.();
	};
	$tasks.detached += 1;
	$begin(task);
}

function $result(task) {
	const value = task.value;
	task.value = undefined;
	task.taken = true;
	if (task.failed) throw value;
	return value;
}

function* $sleep(duration) {
	if ($tasks.blocking) return $pause(duration);
	const task = $tasks.current;
	const queue = $tasks.sleeping;
	task.wakeTime = performance.now() + Math.max(duration, 0);
	let next = queue;
	while (next.previous !== queue && next.previous.wakeTime > task.wakeTime) next = next.previous;
	$insert(task, next);
	yield;
}

function $pause(duration) {
	Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, Math.max(duration, 0));
}

function* $join() {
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
