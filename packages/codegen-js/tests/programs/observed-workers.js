const $tasks = $scheduler();

const $observers = { pending: [], declared: 0 };

const $lane = $ownLane();
const $actions = [put, hide];
const $mail = $mailbox();

function put(counter, amount) {
	counter.contents.hidden = amount;
	counter.contents.count = amount;
	counter.contents.label = "some";
}

function hide(counter, amount) {
	counter.contents.hidden = amount;
}

function show(counter) {
	console.log("block", $look(counter, "count"), $look(counter, "label"));
	return undefined;
}

function* main() {
	let $live$2 = false;
	const counter = new $Worker({count: 1, label: "none", hidden: 0}, ["count", "label"]);
	const log = new $Observer();
	$live$2 = true;
	let deferred = 1;
	try {
		deferred = 2;
		$watch(log, () => show(counter));
		const first = $send(put, [counter, 7]);
		console.log("before", $look(counter, "count"));
		yield* $wait(first);
		console.log("after", $look(counter, "count"));
		const second = $send(hide, [counter, 9]);
		yield* $wait(second);
		const third = $send(put, [counter, 7]);
		yield* $wait(third);
		console.log("end");
	} catch (error) {
		$limit(error);
	} finally {
		if (deferred > 1) yield* $join();
		if ($live$2) end(log);
	}
}

function end(value) {
	$dispose(value);
}

if ($lane > 0) {
	$serve();
} else {
	$run(main);
}

function $source() {
	return { readers: undefined };
}

function $read(source) {
	const reader = $tasks.current?.reader;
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

function $look(worker, name) {
	const sources = worker.sources ??= new Map();
	if (!sources.has(name)) sources.set(name, $source());
	$read(sources.get(name));
	return (worker.shown ?? worker.contents)[name];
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
		external: 0,
		isTurning: false,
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

function $Worker(contents, names = []) {
	this.contents = contents;
	this.names = names;
	this.number = undefined;
	this.shown = undefined;
	this.sources = undefined;
}

function $ownLane() {
	if (Bun.isMainThread || !process.argv.at(-1).startsWith("$lane")) return 0;
	return Number(process.argv.pop().slice(5));
}

function $mailbox() {
	return {
		made: 0,
		unmade: [],
		outbox: [],
		waiting: new Map(),
		handles: new Map(),
		dropped: new FinalizationRegistry($drop),
		// Of the lane of a worker.
		homes: new Map(),
		accepted: new Map(),
		isBusy: false,
		// Of the program.
		isClosed: false,
		lanes: [],
		workers: new Map()
	};
}

function $newNumber() {
	return ++$mail.made * 256 + $lane;
}

function $send(run, inputs) {
	const workers = [];
	const [worker, ...values] = inputs.map((input, index) => index === 0 ? $numberOf(input) : $pack(input, workers));
	const number = $newNumber();
	const task = new $Task(undefined, [number, worker], undefined, undefined, $withdraw);
	$mail.waiting.set(number, task);
	$tell({ kind: "act", number, worker, action: $actions.indexOf(run), values, workers });
	return task;
}

function $withdraw(number, worker) {
	$mail.waiting.delete(number);
	$tell({ kind: "withdraw", number, worker });
}

// A worker can hold others that have no number yet. The first call makes them all.
function $numberOf(worker) {
	if (worker.number !== undefined) return worker.number;
	const { unmade } = $mail;
	worker.number = $newNumber();
	unmade.push(worker);
	if (unmade.length > 1) return worker.number;
	const made = [];
	for (const next of unmade) {
		const { number, names } = next;
		const workers = [];
		const contents = $pack(next.contents, workers);
		next.shown = Object.fromEntries(names.map(name => [name, next.contents[name]]));
		next.contents = undefined;
		$keep(next, 1);
		made.push({ kind: "create", worker: number, contents, workers, names, shown: next.shown });
	}
	unmade.length = 0;
	$tell({ kind: "make", made });
	return worker.number;
}

function $keep(worker, count) {
	const { number } = worker;
	const known = { number, count, handle: new WeakRef(worker) };
	$mail.handles.set(number, known);
	$mail.dropped.register(worker, known);
	return known;
}

function $drop(known) {
	const { number, count } = known;
	if ($mail.handles.get(number) === known) $mail.handles.delete(number);
	$tell({ kind: "drop", worker: number, count });
}

function $handle(number, shown) {
	let known = $mail.handles.get(number);
	let worker = known?.handle.deref();
	if (worker === undefined) {
		worker = new $Worker();
		worker.number = number;
		worker.shown = shown;
		known = $keep(worker, 0);
	}
	known.count += 1;
	return worker;
}

function $pack(value, workers) {
	if (typeof value !== "object") return value;
	const isData = part => {
		const prototype = Object.getPrototypeOf(part);
		return prototype === Object.prototype || prototype === Array.prototype;
	};
	const root = [value];
	const nodes = new Set([root]);
	let isPlain = true;
	let depth = 0;
	for (let level = [root]; level.length > 0; depth += 1) {
		const next = [];
		for (const node of level) {
			const isArray = Array.isArray(node);
			// The next search makes them again.
			if (isArray && node.$index) node.$index = undefined;
			if (isArray && node.slots) node.slots = undefined;
			for (const part of isArray ? node : Object.values(node)) {
				if (typeof part === "function") isPlain = false;
				if (typeof part !== "object" || nodes.has(part) || ArrayBuffer.isView(part)) continue;
				if (isData(part)) {
					nodes.add(part);
					next.push(part);
				} else {
					isPlain = false;
				}
			}
		}
		level = next;
	}
	if (isPlain && depth < 100) return value;
	const places = new Map([...nodes].map((node, place) => [node, place]));
	const links = [];
	const copies = [...nodes].map((node, place) => {
		const copy = Array.isArray(node) ? Object.assign(new Array(node.length), node) : { ...node };
		for (const name in node) {
			const part = node[name];
			const target = part instanceof $Worker ? -workers.push($numberOf(part)) : places.get(part);
			if (target !== undefined) links.push(place, name, target);
			else if (typeof part !== "function" && (typeof part !== "object" || Array.isArray(part) || ArrayBuffer.isView(part))) continue;
			copy[name] = undefined;
		}
		return copy;
	});
	return { $nodes: copies, links };
}

function $unpack(value, workers) {
	const nodes = value?.$nodes;
	if (nodes === undefined) return value;
	const { links } = value;
	for (let i = 0; i < links.length; i += 3) {
		const target = links[i + 2];
		nodes[links[i]][links[i + 1]] = target < 0 ? workers[-target - 1] : nodes[target];
	}
	return nodes[0][0];
}

function $tell(message) {
	if ($lane === 0) $route(0, message);
	else $mail.outbox.push(message);
}

// The end of a turn. A lane also says whether it has tasks that the program has to wait for.
function $post() {
	if ($lane === 0) return $mail.lanes.forEach($postTo);
	const isBusy = $tasks.detached > 0;
	const { outbox } = $mail;
	if (outbox.length === 0 && isBusy === $mail.isBusy) return;
	$mail.isBusy = isBusy;
	$mail.outbox = [];
	globalThis.postMessage({ messages: outbox, isBusy });
}

function $postTo(lane) {
	if (lane.outbox.length === 0) return;
	lane.thread.postMessage(lane.outbox);
	lane.outbox = [];
}

// The contents of a worker can hold the others that were made with it, so all of them are known first.
function $make(from, made) {
	for (const { worker: number, shown } of made) {
		const lane = $chooseLane();
		lane.workers += 1;
		$mail.workers.set(number, { number, lane, actions: 0, holders: new Map([[from, 1]]), shown });
	}
	for (const message of made) $forward($mail.workers.get(message.worker).lane.number, message);
}

function $hold(worker, lane, count) {
	const { holders } = worker;
	const total = (holders.get(lane) ?? 0) + count;
	if (total === 0) holders.delete(lane);
	else holders.set(lane, total);
}

function $route(from, message) {
	const { kind, number } = message;
	if (kind === "make") return $make(from, message.made);
	const worker = $mail.workers.get(message.worker);
	// The answer of an action can cross its cancellation.
	if (worker === undefined) return;
	switch (kind) {
		case "act":
			worker.actions += 1;
			worker.lane.actions += 1;
			$tasks.detached += 1;
			break;
		case "answer":
			worker.actions -= 1;
			worker.lane.actions -= 1;
			if (message.shown) $spread(worker, number % 256, message.shown);
			$forward(number % 256, message);
			$settle();
			return $releaseUnused(worker);
		case "drop":
			$hold(worker, from, -message.count);
			return $releaseUnused(worker);
	}
	$forward(worker.lane.number, message);
}

function $forward(lane, message) {
	const { workers = [] } = message;
	for (const number of workers) $hold($mail.workers.get(number), lane, 1);
	message.shows = workers.map(number => $mail.workers.get(number).shown);
	if (lane === 0) $receive(message);
	else $mail.lanes[lane - 1].outbox.push(message);
}

// The caller receives the changes with the answer.
function $spread(worker, caller, shown) {
	worker.shown = { ...worker.shown, ...shown };
	for (const lane of worker.holders.keys()) {
		if (lane !== caller) $forward(lane, { kind: "show", worker: worker.number, shown });
	}
}

function $releaseUnused(worker) {
	if (worker.actions > 0 || worker.holders.size > 0) return;
	$mail.workers.delete(worker.number);
	worker.lane.workers -= 1;
	$forward(worker.lane.number, { kind: "release", worker: worker.number });
}

function $settle() {
	$tasks.detached -= 1;
	if ($tasks.detached === 0) $tasks.onJoined?.();
}

// A worker keeps its lane. The program opens one more as long as all of them have a worker. Then the
// lane with the fewest actions takes it, since a worker without an action needs no time.
function $chooseLane() {
	const { lanes } = $mail;
	const most = Math.min(navigator.hardwareConcurrency || 4, 255);
	const [best] = lanes.toSorted((a, b) => a.actions - b.actions || a.workers - b.workers);
	if (best?.workers !== 0 && lanes.length < most) return $openLane();
	return best;
}

function $openLane() {
	const number = $mail.lanes.length + 1;
	const thread = new Worker(import.meta.url, { argv: [...process.argv.slice(2), `$lane${number}`] });
	// An error of the host, which the program would have shown too.
	thread.onerror = ({ message }) => console.error(message);
	thread.addEventListener("close", ({ code }) => {
		// Bun gives 1 for a lane that the end of the program closes during its start.
		if (code !== 0 && !$mail.isClosed) process.exit(code);
	});
	const lane = { number, thread, workers: 0, actions: 0, outbox: [], isBusy: false };
	thread.onmessage = ({ data }) => {
		if ($mail.isClosed) return;
		if (data.isBusy && !lane.isBusy) $tasks.detached += 1;
		for (const message of data.messages) $route(number, message);
		if (!data.isBusy && lane.isBusy) $settle();
		lane.isBusy = data.isBusy;
		$tasks.turns();
	};
	$mail.lanes.push(lane);
	return lane;
}

function $closeLanes() {
	$mail.isClosed = true;
	for (const { thread } of $mail.lanes) thread.terminate();
}

function $serve() {
	globalThis.onmessage = ({ data }) => {
		data.forEach($receive);
		$tasks.turns();
	};
	$run(function* () {
		while (true) yield;
	});
}

function $receive(message) {
	const { number } = message;
	const { homes, accepted, waiting } = $mail;
	const workers = (message.workers ?? []).map((number, index) => $handle(number, message.shows[index]));
	const unpack = value => $unpack(value, workers);
	switch (message.kind) {
		case "create": {
			const { names, shown } = message;
			homes.set(message.worker, { contents: unpack(message.contents), first: undefined, last: undefined, names, shown });
			break;
		}
		case "act":
			$accept(message, message.values.map(unpack));
			break;
		case "withdraw":
			if (accepted.get(number)?.inputs) $cancel(accepted.get(number));
			break;
		case "answer": {
			const task = waiting.get(number);
			waiting.delete(number);
			$learn(message);
			if (task === undefined) break;
			const value = unpack(message.value);
			task.failed = message.failed;
			$end(task, task.failed ? new $Failure(value) : value);
			break;
		}
		case "show":
			$learn(message);
			break;
		case "release":
			homes.delete(message.worker);
	}
}

// The first action keeps the worker until its end, and only this one can be ready.
function $accept({ number, worker, action: run }, values) {
	const home = $mail.homes.get(worker);
	const action = new $Task($actions[run], [home, ...values]);
	action.onEnd = () => {
		action.onEnd = undefined;
		$mail.accepted.delete(number);
		$answerCaller(number, worker, home, action);
		if (home.first !== action) return;
		while (home.first?.rank !== undefined) home.first = home.first.after;
		if (home.first !== undefined) $wake(home.first);
	};
	$mail.accepted.set(number, action);
	if (home.first !== undefined) {
		home.last = home.last.after = action;
		return;
	}
	home.first = home.last = action;
	$wake(action);
}

// An action that never began can leave in the middle of another one, whose changes stay hidden.
function $answerCaller(number, worker, home, action) {
	const { failed, cancelled } = action;
	const workers = [];
	const value = cancelled ? undefined : $pack(failed ? action.value.value : action.value, workers);
	const shown = cancelled ? undefined : $changes(home);
	$tell({ kind: "answer", number, worker, failed, value, workers, shown });
}

function $changes(home) {
	const { names, shown, contents } = home;
	const changed = names.filter(name => !$isSame(shown[name], contents[name]));
	if (changed.length === 0) return undefined;
	const changes = Object.fromEntries(changed.map(name => [name, contents[name]]));
	home.shown = { ...shown, ...changes };
	return changes;
}

function $isSame(left, right) {
	if (left?.$t === undefined || left.$t !== right?.$t) return left === right;
	return $isSame(left.value, right.value);
}

function $learn({ worker: number, shown }) {
	const worker = $mail.handles.get(number)?.handle.deref();
	if (worker === undefined || shown === undefined) return;
	worker.shown = { ...worker.shown, ...shown };
	for (const name in shown) $change(worker.sources?.get(name));
}

function* $wait(task) {
	if (task.rank === undefined) yield* $waitFor([task], () => true);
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
	let timer;
	const turns = () => {
		if ($tasks.isTurning) return;
		$tasks.isTurning = true;
		clearTimeout(timer);
		let start;
		try {
			$flush();
			while (root.rank === undefined) {
				const task = next();
				if (task === undefined) $post();
				if (task === yielded.next) {
					start ??= $tasks.turnStart;
					if ($tasks.turnStart - start > 8) {
						$tasks.isTurning = false;
						timer = setTimeout(turns);
						return;
					}
				}
				if (task === undefined) {
					$tasks.isTurning = false;
					if (sleeping.next === sleeping) return;
					const delay = Math.ceil(sleeping.next.wakeTime - $tasks.turnStart);
					timer = setTimeout(turns, Math.min(delay, 2 ** 31 - 1));
					return;
				}
				$advance(task);
				$flush();
				for (const cancelled of cancellations) {
					$cancel(cancelled);
					$flush();
				}
				cancellations.length = 0;
				$post();
			}
			$closeLanes();
			finish?.(root);
		} catch (error) {
			$limit(error);
		}
	};
	const root = $start(entry, []);
	$tasks.turns = turns;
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
