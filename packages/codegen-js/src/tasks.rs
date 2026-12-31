//! The runtime of the tasks: section 3.7 of `design/javascript-output.md`. A program without
//! tasks holds none of it.

use crate::workers;

/// The parts of the runtime. A module holds those that it calls, and what they need.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Helper {
	/// The state of the run, and what starts, runs, ends and cancels a task.
	Core,
	Start,
	Detach,
	/// The handle of a worker, then what gives it actions.
	Worker,
	Send,
	Cancel,
	Result,
	IsCancelled,
	IsClosing,
	IsTask,
	Wait,
	WaitFor,
	First,
	FirstFailed,
	Earliest,
	TakeTurn,
	Yield,
	Ticket,
	Park,
	Wake,
	YieldIfLong,
	Sleep,
	Pause,
	External,
	Block,
	Join,
	Run,
}

/// The names of the helpers in the order of [`Helper`], then the others of [`CORE`].
pub const NAMES: [&str; 76] = [
	"$scheduler",
	"$start",
	"$detach",
	"$Worker",
	"$send",
	"$cancel",
	"$result",
	"$isCancelled",
	"$isClosing",
	"$isTask",
	"$wait",
	"$waitFor",
	"$first",
	"$firstFailed",
	"$earliest",
	"$takeTurn",
	"$yield",
	"$ticket",
	"$park",
	"$unpark",
	"$yieldIfLong",
	"$sleep",
	"$pause",
	"$external",
	"$block",
	"$join",
	"$run",
	"$tasks",
	"$Task",
	"$firstTurn",
	"$insert",
	"$remove",
	"$wake",
	"$begin",
	"$enter",
	"$advance",
	"$end",
	"$livingStarter",
	"$runs",
	"$lane",
	"$actions",
	"$shared",
	"$mail",
	"$mailbox",
	"$ownLane",
	"$newNumber",
	"$withdraw",
	"$numberOf",
	"$keep",
	"$drop",
	"$handle",
	"$pack",
	"$unpack",
	"$tell",
	"$post",
	"$postTo",
	"$isExposed",
	"$share",
	"$lanesRest",
	"$make",
	"$hold",
	"$route",
	"$forward",
	"$spread",
	"$releaseUnused",
	"$settle",
	"$chooseLane",
	"$openLane",
	"$closeLanes",
	"$serve",
	"$receive",
	"$accept",
	"$answerCaller",
	"$changes",
	"$isSame",
	"$learn",
];

pub fn name(helper: Helper) -> &'static str {
	NAMES[helper as usize]
}

/// The state of the run, which every helper below shares. The entry runs before the lines of the
/// helpers, so this declaration opens the module.
pub const STATE: &str = "const $tasks = $scheduler();\n";

/// The globals that the runtime reads.
pub const GLOBALS: [&str; 8] = [
	"AbortController",
	"Atomics",
	"Int32Array",
	"SharedArrayBuffer",
	"Symbol",
	"clearTimeout",
	"performance",
	"setTimeout",
];

/// A queue is a ring of tasks around a node that is not a task, so that a cancelled task leaves
/// it at once. A task that stands in no queue is its own neighbour.
///
/// `$tasks.current` is the task whose code runs. The drops of a task run inside the turn of
/// another one, its `outer`.
const CORE: &str = r#"function $scheduler() {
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
[parks]		parked: new Map(),
[parks]		tickets: 0,
		current: undefined,
		blocking: 0,
		detached: 0,
		ends: 0,
		turnStart: 0,
		onJoined: undefined,
[events]		external: 0,
[events]		isTurning: false,
[page]		isClosed: false,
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
"#;

const START: &str = r#"function $start(run, inputs, destroy, abandon) {
	const task = new $Task(run, inputs, $tasks.current, destroy, abandon);
	$begin(task);
	return task;
}
"#;

// The run of an observer ends the tasks that it started, and a task that has ended can be cancelled.
const DETACH: &str = r#"[no observers]function $detach(run, inputs) {
[no observers]	const task = new $Task(run, inputs);
[observers]function $detach(run, inputs, abandon) {
[observers]	const task = new $Task(run, inputs, undefined, undefined, abandon);
	task.onEnd = () => {
[observers]		task.onEnd = undefined;
		$tasks.detached -= 1;
		if ($tasks.detached === 0) $tasks.onJoined?.();
	};
	$tasks.detached += 1;
[observers]	$tasks.current?.reader?.tasks.push(task);
	$begin(task);
}
"#;

const RESULT: &str = r#"function $result(task) {
	const value = task.value;
	task.value = undefined;
	task.taken = true;
	if (task.failed) throw value;
	return value;
}
"#;

const IS_CANCELLED: &str = r#"function $isCancelled(task) {
	return task.cancelled;
}
"#;

const IS_CLOSING: &str = r#"function $isClosing() {
	return $tasks.isClosing;
}
"#;

const IS_TASK: &str = r#"function $isTask(value) {
	return value instanceof $Task;
}
"#;

// `decides` tells whether the end of a task answers the question of the one that waits. A
// cancelled wait runs the `finally` too, so no task keeps the way back to one that left.
const WAIT_FOR: &str = r#"function* $waitFor(tasks, decides) {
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
"#;

const WAIT: &str = r#"function* $wait(task) {
	if (task.rank === undefined) yield* $waitFor([task], () => true);
}
"#;

const EARLIEST: &str = r#"function $earliest(tasks, matches) {
	let first = -1;
	tasks.forEach((task, index) => {
		if (matches(task) && (first < 0 || task.rank < tasks[first].rank)) first = index;
	});
	return first;
}
"#;

const FIRST: &str = r#"function* $first(tasks) {
	const ended = task => task.rank !== undefined;
	if (!tasks.some(ended)) yield* $waitFor(tasks, ended);
	return $earliest(tasks, ended);
}
"#;

const FIRST_FAILED: &str = r#"function* $firstFailed(tasks) {
	const lost = task => task.failed || task.cancelled;
	let running = tasks.filter(task => task.rank === undefined).length;
	if (running > 0 && !tasks.some(lost)) {
		yield* $waitFor(tasks, task => lost(task) || --running === 0);
	}
	return $earliest(tasks, lost);
}
"#;

const TAKE_TURN: &str = r#"function $takeTurn(task) {
	if (task.next !== task) $advance(task);
}
"#;

const TICKET: &str = r#"function $ticket() {
	return ++$tasks.tickets;
}
"#;

const PARK: &str = r#"function* $park(ticket) {
	$tasks.parked.set(ticket, $tasks.current);
	try {
		yield* $waitFor([]);
	} finally {
		$tasks.parked.delete(ticket);
	}
}
"#;

const UNPARK: &str = r#"function $unpark(ticket) {
	const task = $tasks.parked.get(ticket);
	if (task !== undefined) $wake(task);
}
"#;

const YIELD: &str = r#"function* $yield() {
	if ($tasks.blocking) return;
	$insert($tasks.current, $tasks.yielded);
	yield;
}
"#;

const YIELD_IF_LONG: &str = r#"function* $yieldIfLong() {
	if (performance.now() - $tasks.turnStart > 4) yield* $yield();
}
"#;

// The queue stands in the order of the ends, then of the calls.
const SLEEP: &str = r#"function* $sleep(duration) {
	if ($tasks.blocking) return $pause(duration);
	const task = $tasks.current;
	const queue = $tasks.sleeping;
	task.wakeTime = performance.now() + Math.max(duration, 0);
	let next = queue;
	while (next.previous !== queue && next.previous.wakeTime > task.wakeTime) next = next.previous;
	$insert(task, next);
	yield;
}
"#;

const PAUSE: &str = r#"function $pause(duration) {
[page]	console.error("stop: a page can't wait without `await`");
[page]	process.exit(101);
[no page]	Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, Math.max(duration, 0));
}
"#;

// The platform does something for the task, which goes on with what it gives. The signal says that
// nobody waits any more.
const EXTERNAL: &str = r#"function* $external(begin) {
	const task = $tasks.current;
	const left = new AbortController();
	let given, error;
	const receive = () => {
		if (left.signal.aborted) return;
		$wake(task);
		$tasks.turns();
	};
	begin(left.signal).then(value => { given = value; }, thrown => { error = thrown; }).then(receive);
	$tasks.external += 1;
	try {
		yield* $waitFor([]);
	} finally {
		$tasks.external -= 1;
		left.abort();
	}
	if (error !== undefined) throw error;
	return given;
}
"#;

// Nothing yields in a blocking call, so the first step of the generator is its end.
const BLOCK: &str = r#"function $block(calls) {
	$tasks.blocking += 1;
	try {
		return calls.next().value;
	} finally {
		$tasks.blocking -= 1;
	}
}
"#;

// Nothing runs any more in a page that closes.
const JOIN: &str = r#"function* $join() {
[watch]	$flush();
	const task = $tasks.current;
[no page]	while ($tasks.detached > 0) {
[page]	while ($tasks.detached > 0 && !$tasks.isClosed) {
		$tasks.onJoined = () => $wake(task);
		yield;
		$tasks.onJoined = undefined;
	}
	$tasks.isClosing = true;
}
"#;

// A timer of the host can ring early: the loop then finds no task and asks for the time left. A
// delay above 31 bits would ring at once. A task that only yields could run for ever: after some
// time, the browser has its turn.
const RUN: &str = r#"function $run(entry, finish) {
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
[events]	let timer;
	const turns = () => {
[events]		if ($tasks.isTurning) return;
[events]		$tasks.isTurning = true;
[events]		clearTimeout(timer);
[events]		let start;
		try {
[workers][watch]			$flush();
			while (root.rank === undefined) {
				const task = next();
[workers][no parks]				if (task === undefined) $post();
[workers][parks]				if (task === undefined) $post(sleeping.next === sleeping && $tasks.external === 0);
[parks][no events]				if (task === undefined && sleeping.next === sleeping) {
[parks][events][no workers][no page]				if (task === undefined && sleeping.next === sleeping && $tasks.external === 0) {
[parks][workers][no page]				if (task === undefined && sleeping.next === sleeping && $tasks.external === 0 && $lanesRest()) {
[parks][no page]					console.error("stop: every task waits, and nothing can wake one");
[parks][no page]					process.exit(101);
[parks][no page]				}
[events]				if (task === yielded.next) {
[events]					start ??= $tasks.turnStart;
[events]					if ($tasks.turnStart - start > 8) {
[events]						$tasks.isTurning = false;
[events]						timer = setTimeout(turns);
[events]						return;
[events]					}
[events]				}
				if (task === undefined) {
[events]					$tasks.isTurning = false;
[events]					if (sleeping.next === sleeping) return;
					const delay = Math.ceil(sleeping.next.wakeTime - $tasks.turnStart);
[no events]					setTimeout(turns, Math.min(delay, 2 ** 31 - 1));
[events]					timer = setTimeout(turns, Math.min(delay, 2 ** 31 - 1));
					return;
				}
				$advance(task);
[no watch]				for (const cancelled of cancellations) $cancel(cancelled);
[watch]				$flush();
[watch]				for (const cancelled of cancellations) {
[watch]					$cancel(cancelled);
[watch]					$flush();
[watch]				}
				cancellations.length = 0;
[workers]				$post();
[page]				if ($tasks.isClosed) return end();
			}
[workers]			$closeLanes();
			finish?.(root);
		} catch (error) {
[page][workers]			$closeLanes();
			$limit(error);
		}
	};
	const root = $start(entry, []);
[page]	const end = () => {
[page]		if (root.rank !== undefined) return;
[page]		$cancel(root);
[page][watch]		$flush();
[page][workers]		$closeLanes();
[page]	};
[events]	$tasks.turns = turns;
	turns();
[page]	return () => {
[page]		$tasks.isClosed = true;
[page]		if ($tasks.isTurning) return;
[page]		$tasks.isTurning = true;
[page]		end();
[page]	};
}
"#;

/// `$forward` when a call can wait. It then gives a generator, and fails while this one runs. The
/// type of the callback does not tell its helper whether it waits, but its result does.
pub const FORWARD: &str = r#"function $forward(invoke, positions, ...args) {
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
"#;

/// The text of a helper, and the ones that it needs. [`crate::observers::Uses`] selects its lines.
pub fn text(helper: Helper) -> (&'static str, &'static [Helper]) {
	match helper {
		Helper::Core => (CORE, &[]),
		Helper::Start => (START, &[Helper::Core]),
		Helper::Detach => (DETACH, &[Helper::Core]),
		Helper::Worker => (workers::WORKER, &[]),
		Helper::Send => (workers::SEND, &[Helper::Core, Helper::Worker]),
		// The end of a turn cancels too: the core has the text.
		Helper::Cancel => ("", &[Helper::Core]),
		Helper::Result => (RESULT, &[]),
		Helper::IsCancelled => (IS_CANCELLED, &[]),
		Helper::IsClosing => (IS_CLOSING, &[Helper::Core]),
		Helper::IsTask => (IS_TASK, &[Helper::Core]),
		Helper::Wait => (WAIT, &[Helper::WaitFor]),
		Helper::WaitFor => (WAIT_FOR, &[Helper::Core]),
		Helper::First => (FIRST, &[Helper::WaitFor, Helper::Earliest]),
		Helper::FirstFailed => (FIRST_FAILED, &[Helper::WaitFor, Helper::Earliest]),
		Helper::Earliest => (EARLIEST, &[]),
		Helper::TakeTurn => (TAKE_TURN, &[Helper::Core]),
		Helper::Ticket => (TICKET, &[Helper::Park]),
		Helper::Park => (PARK, &[Helper::WaitFor]),
		Helper::Wake => (UNPARK, &[Helper::Park]),
		Helper::Yield => (YIELD, &[Helper::Core]),
		Helper::YieldIfLong => (YIELD_IF_LONG, &[Helper::Yield]),
		Helper::Sleep => (SLEEP, &[Helper::Core, Helper::Pause]),
		Helper::Pause => (PAUSE, &[]),
		Helper::External => (EXTERNAL, &[Helper::WaitFor]),
		Helper::Block => (BLOCK, &[Helper::Core]),
		Helper::Join => (JOIN, &[Helper::Core]),
		Helper::Run => (RUN, &[Helper::Start]),
	}
}
