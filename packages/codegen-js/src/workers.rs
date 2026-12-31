//! The workers of a program: section 3.12 of `design/javascript-output.md`.
//!
//! A lane is a `Worker` of the host, which runs the same script as the program and only its actions.
//! The lanes only speak to the program, which passes on what one of them says to another. So a
//! single place knows the order of everything, and where each worker is.

use std::collections::BTreeSet;

use fa_ir::{Function, FunctionId, ModuleId, Program, Reference, Statement};

use crate::Host;

/// The globals that the runtime reads.
pub const GLOBALS: [&str; 14] = [
	"ArrayBuffer",
	"Blob",
	"Bun",
	"FinalizationRegistry",
	"Map",
	"Set",
	"URL",
	"WeakRef",
	"Worker",
	"globalThis",
	"navigator",
	"onmessage",
	"postMessage",
	"$page",
];

/// What the actions of a program can reach. The other lanes need nothing else.
#[derive(Default)]
pub struct Reach {
	/// What runs in another lane, in the order of the program.
	pub actions: Vec<FunctionId>,
	pub modules: BTreeSet<ModuleId>,
}

impl Reach {
	pub fn of(program: &Program) -> Self {
		let actions = program
			.functions
			.iter()
			.flat_map(|function| actions(function));
		let actions = Vec::from_iter(BTreeSet::from_iter(actions));
		let mut pending = actions.clone();
		let (mut seen, mut modules) = (BTreeSet::new(), BTreeSet::new());
		while let Some(function) = pending.pop() {
			if !seen.insert(function) {
				continue;
			}
			for reference in program.function(function).references() {
				match reference {
					Reference::Function(function) => pending.push(function),
					Reference::Module(module) => {
						modules.insert(module);
					}
				}
			}
		}
		Self { actions, modules }
	}
}

fn actions(function: &Function) -> impl Iterator<Item = FunctionId> + use<'_> {
	let starts = function.body.all_statements().filter_map(Statement::start);
	starts
		.filter(|start| start.is_action)
		.map(|start| start.function)
}

/// Whether the program sends actions, and then needs other lanes.
pub fn are_used(program: &Program) -> bool {
	let mut functions = program.functions.iter();
	functions.any(|function| actions(function).next().is_some())
}

/// The declarations that the helpers share. The script of a page receives the number of its lane.
pub fn state(host: Host, actions: &[&str], shared: &[String]) -> String {
	let lane = match host {
		Host::Bun => "const $lane = $ownLane();\n",
		Host::Page => "",
	};
	let shared = match shared {
		[] => String::new(),
		_ => format!("const $shared = new Map([{}]);\n", shared.join(", ")),
	};
	let actions = actions.join(", ");
	format!("{lane}const $actions = [{actions}];\n{shared}const $mail = $mailbox();\n")
}

/// A handle. It holds the contents until a lane has them, then the number of the worker.
pub const WORKER: &str = r#"function $Worker(contents, names = []) {
	this.contents = contents;
	this.names = names;
	this.number = undefined;
	this.shown = undefined;
	this.sources = undefined;
}
"#;

/// The messages of a turn leave together at its end, so an action cancelled during this turn never
/// begins. A number holds the lane that gave it.
///
/// `holders` counts the handles that each lane received. A lane says how many it had received when
/// it dropped the last one, so a handle still on its way keeps the worker.
///
/// `postMessage` refuses a function, which a hidden field can hold, and a deep value. It would also
/// copy a handle. So a value with one of them travels as the list of its objects, with the links
/// between them.
pub const SEND: &str = r#"[no page]function $ownLane() {
[no page]	if (Bun.isMainThread || !process.argv.at(-1).startsWith("$lane")) return 0;
[no page]	return Number(process.argv.pop().slice(5));
[no page]}
[no page]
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
[parks]		received: 0,
[parks]		rested: 0,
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
[shown]		next.shown = Object.fromEntries(names.map(name => [name, next.contents[name]]));
		next.contents = undefined;
		$keep(next, 1);
[no shown]		made.push({ kind: "create", worker: number, contents, workers });
[shown]		made.push({ kind: "create", worker: number, contents, workers, names, shown: next.shown });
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

[no shown]function $handle(number) {
[shown]function $handle(number, shown) {
	let known = $mail.handles.get(number);
	let worker = known?.handle.deref();
	if (worker === undefined) {
		worker = new $Worker();
		worker.number = number;
[shown]		worker.shown = shown;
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
[no parks]function $post() {
[parks]function $post(rests = false) {
	if ($lane === 0) return $mail.lanes.forEach($postTo);
	const isBusy = $tasks.detached > 0;
	const { outbox } = $mail;
[no parks]	if (outbox.length === 0 && isBusy === $mail.isBusy) return;
[parks]	const { received } = $mail;
[parks]	if (outbox.length === 0 && isBusy === $mail.isBusy && !(rests && $mail.rested < received)) return;
[parks]	if (rests) $mail.rested = received;
	$mail.isBusy = isBusy;
	$mail.outbox = [];
[no parks]	globalThis.postMessage({ messages: outbox, isBusy });
[parks]	globalThis.postMessage({ messages: outbox, isBusy, rested: $mail.rested });
}

function $postTo(lane) {
[shares]	if (lane.missing.some($isExposed)) $share(lane);
	if (lane.outbox.length === 0) return;
	lane.thread.postMessage(lane.outbox);
	lane.outbox = [];
[parks]	lane.sent += 1;
}

[shares]function $isExposed(module) {
[shares]	return $modules[module] !== undefined;
[shares]}
[shares]
[shares]// No action can use a value of a module that changes, so a lane receives each one once.
[shares]function $share(lane) {
[shares]	const { outbox } = lane;
[shares]	lane.outbox = [];
[shares]	for (const module of lane.missing.filter($isExposed)) {
[shares]		const workers = [];
[shares]		const given = $modules[module];
[shares]		const value = $pack(typeof given === "function" ? given() : given.value, workers);
[shares]		$forward(lane.number, { kind: "share", module, value, workers });
[shares]	}
[shares]	lane.missing = lane.missing.filter(module => !$isExposed(module));
[shares]	lane.outbox = lane.outbox.concat(outbox);
[shares]}
[shares]
[parks]// Whether nothing can come from the other lanes.
[parks]function $lanesRest() {
[parks]	return $lane === 0 && $mail.lanes.every(lane => lane.rested === lane.sent);
[parks]}
[parks]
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
[shown]			if (message.shown) $spread(worker, number % 256, message.shown);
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
[shown]	message.shows = workers.map(number => $mail.workers.get(number).shown);
	if (lane === 0) $receive(message);
	else $mail.lanes[lane - 1].outbox.push(message);
}

[shown]// The caller receives the changes with the answer.
[shown]function $spread(worker, caller, shown) {
[shown]	worker.shown = { ...worker.shown, ...shown };
[shown]	for (const lane of worker.holders.keys()) {
[shown]		if (lane !== caller) $forward(lane, { kind: "show", worker: worker.number, shown });
[shown]	}
[shown]}
[shown]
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
[no page]	const thread = new Worker(import.meta.url, { argv: [...process.argv.slice(2), `$lane${number}`] });
[no page]	// An error of the host, which the program would have shown too.
[no page]	thread.onerror = ({ message }) => console.error(message);
[no page]	thread.addEventListener("close", ({ code }) => {
[no page]		// Bun gives 1 for a lane that the end of the program closes during its start.
[no page]		if (code !== 0 && !$mail.isClosed) process.exit(code);
[no page]	});
[page]	const script = new Blob([`"use strict";\n(${$page})(${number});\n`], { type: "text/javascript" });
[page]	const thread = new Worker(URL.createObjectURL(script));
[page]	thread.onerror = () => {
[page]		$tasks.isTurning = true;
[page]		$closeLanes();
[page]	};
	const lane = { number, thread, workers: 0, actions: 0, outbox: [], isBusy: false };
[parks]	lane.sent = lane.rested = 0;
[shares]	lane.missing = [...$shared.keys()];
	thread.onmessage = ({ data }) => {
		if ($mail.isClosed) return;
		if (data.isBusy && !lane.isBusy) $tasks.detached += 1;
		for (const message of data.messages) $route(number, message);
		if (!data.isBusy && lane.isBusy) $settle();
		lane.isBusy = data.isBusy;
[parks]		lane.rested = data.rested;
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
[parks]		$mail.received += 1;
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
[no shown]	const workers = (message.workers ?? []).map(number => $handle(number));
[shown]	const workers = (message.workers ?? []).map((number, index) => $handle(number, message.shows[index]));
	const unpack = value => $unpack(value, workers);
	switch (message.kind) {
		case "create": {
[no shown]			homes.set(message.worker, { contents: unpack(message.contents), first: undefined, last: undefined });
[shown]			const { names, shown } = message;
[shown]			homes.set(message.worker, { contents: unpack(message.contents), first: undefined, last: undefined, names, shown });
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
[shown]			$learn(message);
			if (task === undefined) break;
			const value = unpack(message.value);
			task.failed = message.failed;
			$end(task, task.failed ? new $Failure(value) : value);
			break;
		}
[shown]		case "show":
[shown]			$learn(message);
[shown]			break;
[shares]		case "share":
[shares]			$modules[message.module] = $shared.get(message.module)(unpack(message.value));
[shares]			break;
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
[no shown]	$tell({ kind: "answer", number, worker, failed, value, workers });
[shown]	const shown = cancelled ? undefined : $changes(home);
[shown]	$tell({ kind: "answer", number, worker, failed, value, workers, shown });
}
[shown]
[shown]function $changes(home) {
[shown]	const { names, shown, contents } = home;
[shown]	const changed = names.filter(name => !$isSame(shown[name], contents[name]));
[shown]	if (changed.length === 0) return undefined;
[shown]	const changes = Object.fromEntries(changed.map(name => [name, contents[name]]));
[shown]	home.shown = { ...shown, ...changes };
[shown]	return changes;
[shown]}
[shown]
[shown]function $isSame(left, right) {
[shown]	if (left?.$t === undefined || left.$t !== right?.$t) return left === right;
[shown]	return $isSame(left.value, right.value);
[shown]}
[shown]
[shown]function $learn({ worker: number, shown }) {
[shown]	const worker = $mail.handles.get(number)?.handle.deref();
[shown]	if (worker === undefined || shown === undefined) return;
[shown]	worker.shown = { ...worker.shown, ...shown };
[shown][observers]	for (const name in shown) $change(worker.sources?.get(name));
[shown]}
"#;
