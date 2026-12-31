"use strict";
(function $page($lane) {
const process = {
	argv: [],
	exit(status) {
		throw new Error(`The program stopped with the status ${status}`);
	}
};

// renderer.js
const $file0 = $lane > 0 ? {} : (() => {
const saved = 1;
function start(run, close) { run(); }

return { create, label, watch, insert, remove, display, start, destroy };
})();

// tools.js
const $file1 = (() => {
function size(text) { return text.length; }

return { size, load };
})();

const $elements = new Map();
{
const $tasks = $scheduler();

const $actions = [add];
const $mail = $mailbox();

function* main() {
	const element = 1;
	const press = pressed;
	const change = changed;
	try {
		element_create(element);
		element_label(element, "title");
		element_flags(element, press, element);
		element_watch(element, "width", change);
		element_insert(element, element);
		element_remove(element);
		element_display(element);
		element_destroy(element);
		const size$ = platform_size("a");
		console.log(size$);
		yield* platform_load("b");
		$detach(save, [size$]);
		const counter = new $Worker({count: 1});
		const first = $send(add, [counter, 7]);
		yield* $wait(first);
	} catch (error) {
		$limit(error);
	} finally {
		yield* $join();
	}
}

function* save(size$) {
	yield* $sleep(1);
	console.log("saved", size$);
}

function add(counter, amount) {
	counter.contents.count = amount;
}

function pressed() {
	console.log("pressed");
}

function changed(value) {
	console.log("changed", value);
}

function element_create(value0) {
	$elements.set(value0, $file0.create());
}

function element_destroy(value0) {
	$file0.destroy($elements.get(value0));
	$elements.delete(value0);
}

function element_label(value0, value1) {
	$file0.label($elements.get(value0), value1);
}

function element_flags(value0, value1, value2) {
	$write(set => $file0.flags($elements.get(value0), value1, set), value2);
}

function element_watch(value0, value1, value2) {
	$write(set => $file0.watch($elements.get(value0), value1, set), value2);
}

function element_insert(value0, value1) {
	$file0.insert($elements.get(value0), $elements.get(value1));
}

function element_remove(value0) {
	$file0.remove($elements.get(value0));
}

function element_display(value0) {
	$file0.display($elements.get(value0));
}

function platform_size(value0) {
	return $file1.size(value0);
}

function* platform_load(value0) {
	return yield* $external(signal => $file1.load(value0, signal));
}

if ($lane > 0) {
	$serve();
} else {
	let $close;
	$file0.start(() => {
		$close = $run(main);
	}, () => $close?.());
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
		isClosed: false,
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

function $Worker(contents, names = []) {
	this.contents = contents;
	this.names = names;
	this.number = undefined;
	this.shown = undefined;
	this.sources = undefined;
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
		next.contents = undefined;
		$keep(next, 1);
		made.push({ kind: "create", worker: number, contents, workers });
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

function $handle(number) {
	let known = $mail.handles.get(number);
	let worker = known?.handle.deref();
	if (worker === undefined) {
		worker = new $Worker();
		worker.number = number;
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
	if (lane === 0) $receive(message);
	else $mail.lanes[lane - 1].outbox.push(message);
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
	const script = new Blob([`"use strict";\n(${$page})(${number});\n`], { type: "text/javascript" });
	const thread = new Worker(URL.createObjectURL(script));
	thread.onerror = () => {
		$tasks.isTurning = true;
		$closeLanes();
	};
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
	const workers = (message.workers ?? []).map(number => $handle(number));
	const unpack = value => $unpack(value, workers);
	switch (message.kind) {
		case "create": {
			homes.set(message.worker, { contents: unpack(message.contents), first: undefined, last: undefined });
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
			if (task === undefined) break;
			const value = unpack(message.value);
			task.failed = message.failed;
			$end(task, task.failed ? new $Failure(value) : value);
			break;
		}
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
	$tell({ kind: "answer", number, worker, failed, value, workers });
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
	console.error("stop: a page can't wait without `await`");
	process.exit(101);
}

function* $external(begin) {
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

function* $join() {
	const task = $tasks.current;
	while ($tasks.detached > 0 && !$tasks.isClosed) {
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
				for (const cancelled of cancellations) $cancel(cancelled);
				cancellations.length = 0;
				$post();
				if ($tasks.isClosed) return end();
			}
			$closeLanes();
			finish?.(root);
		} catch (error) {
			$closeLanes();
			$limit(error);
		}
	};
	const root = $start(entry, []);
	const end = () => {
		if (root.rank !== undefined) return;
		$cancel(root);
		$closeLanes();
	};
	$tasks.turns = turns;
	turns();
	return () => {
		$tasks.isClosed = true;
		if ($tasks.isTurning) return;
		$tasks.isTurning = true;
		end();
	};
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

function $event(call) {
	return (...values) => {
		$wake(new $Task(call, values.map($received)));
		$tasks.turns();
	};
}

function $answer(call) {
	return (...values) => {
		try {
			return call(...values.map($received));
		} catch (error) {
			$tasks.isTurning = true;
			$limit(error);
		}
	};
}

function $write(run, call) {
	const later = $event(call);
	let runs = true;
	run(value => runs ? call($received(value)) : later(value));
	runs = false;
}

function $received(value) {
	if (value === null || value === undefined) return undefined;
	if (typeof value !== "object") return value;
	if (ArrayBuffer.isView(value)) return value.slice();
	if (Array.isArray(value)) return value.map($received);
	const fields = {};
	for (const name in value) {
		if (typeof value[name] !== "function") fields[name] = $received(value[name]);
	}
	return fields;
}
}
})(0);
