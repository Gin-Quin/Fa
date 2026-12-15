// Workers on JavaScript (design/async.md §3.4, step J2): a worker is a
// thread of its own, `worker_threads` on Bun and Node, a Web Worker on the
// web, and its calls are messages.
//
// - `MathWorker { … }` starts a thread running `$worker.js` (written next to
//   `main.js`): it initializes the module-level values of the program, then
//   imports the worker's module and keeps the state it was sent
//   (`faWorkerServe`). The state, the arguments and the results cross by
//   structured clone: they are copies, as natively; walked by `faShare` and
//   `faRevive` when their types hold what a clone loses (`walk`).
// - Its calls run one at a time, in the order they were sent (A9), with the
//   synchronous instance of the method (`Type$method$sync` when it may
//   suspend): an `await` in the worker's code waits there.
// - A call is awaited (`faWorkerCall`) or started (`faWorkerStart`: the
//   message is sent at once, so later changes of the arguments don't reach
//   it); a blocking call is `CONC010` (only threads of `native` can wait).
//   Cancelling a call that hasn't run yet removes it from the worker's line;
//   a call that runs ends there, and its result is dropped.
// - A Fa error thrown by a call is rebuilt with its class (the classes the
//   method may throw are given by the call); a stop in a worker ends the
//   program, as natively.
// - `stop()` ends the thread once its calls are done; an idle worker
//   doesn't keep the process alive.
// - `WorkerPool(T) { count, state, maxQueueSize, timeout }`: `count` workers
//   made from copies of `state`; `await pool.submit(work)` waits while
//   `maxQueueSize` works are queued, and gives the task of the work, which
//   runs once a worker is free. With a `timeout`, a work that takes longer
//   fails with `WorkerTimeout`: its worker's thread is terminated and
//   replaced by one made from a fresh copy of `state`. The submitted
//   function runs on the main thread; its calls of the worker run on the
//   worker's thread.
//
// Each helper starts at a `// @fa-helper <name> deps: <names>` line and ends at
// the next one: `fa-codegen-js` extracts only the helpers a program uses.

import { FaHashMap, FaPool, FaSet, FaValuePool } from "./collections.js";
import { FaAtomic, FaChannel, FaMutex, faSharedHandle } from "./concurrency.js";
import { FaError } from "./errors.js";
import { faExit, faIsError, faWriteError } from "./main.js";
import { FaStop, faStopMessage } from "./stops.js";
import {
	faAlive,
	faCallValue,
	faCancelSignal,
	faEnd,
	faRemove,
	faRunTask,
	faSettle,
	FaTask,
	faWhenDone,
} from "./tasks.js";

// @fa-helper WorkerTimeout deps: FaError
/** A work of a worker pool that took longer than the pool's `timeout`. */
export class WorkerTimeout extends FaError {
	static faName = this.register("WorkerTimeout");
}

// @fa-helper faWorkerKinds deps: FaAtomic FaMutex FaChannel FaSet FaHashMap FaValuePool FaPool
/** The index on the wire names a runtime class in each thread. @type {any[]} */
export const faWorkerKinds = [
	FaAtomic,
	FaMutex,
	FaChannel,
	FaSet,
	FaHashMap,
	FaValuePool,
	FaPool,
	Map,
];

// @fa-helper faShare deps: faWorkerKinds faSharedHandle
/**
 * Flatten a message so neither our walk nor structured clone recurses.
 * Each entry holds a kind, shallow payload and pairs of parent and slot. The
 * first entry wraps the root so even a scalar has a slot. Only fresh
 * shells lose their children, never the caller's records or arrays.
 * @param {any} value
 * @returns {any[]}
 */
export function faShare(value) {
	/** @type {any[]} */
	const packet = [[-1, [value]]];
	const handles = new Map();
	for (let parent = 0; parent < packet.length; parent++) {
		const payload = packet[parent][1];
		/** @param {string | number} key */
		const visit = (key) => {
			const item = payload[key];
			if (item === null || typeof item !== "object") return;
			const prototype = Object.getPrototypeOf(item);
			const kind = faWorkerKinds.findIndex((type) => type.prototype === prototype);
			const type = faWorkerKinds[kind];
			if (type?.prototype[faSharedHandle]) {
				let entry = handles.get(item);
				if (!entry) {
					type.prototype.share.call(item);
					entry = [kind, { cell: item.cell, bytes: item.bytes, argument: item.workerArgument }];
					handles.set(item, entry);
				}
				entry.push(parent, key);
			} else if (type) {
				// Map entries are pairs, so the walk visits both keys and values.
				packet.push([kind, Array.from(item), parent, key]);
			} else if (Array.isArray(item)) {
				packet.push([kind, item.slice(), parent, key]);
			} else if (prototype === Object.prototype || prototype === null) {
				packet.push([kind, { ...item }, parent, key]);
			} else {
				// Native sets of primitives, byte storage and other cloneable leaves.
				return;
			}
			payload[key] = undefined;
		};
		if (Array.isArray(payload)) {
			for (let index = 0; index < payload.length; index++) visit(index);
		} else {
			for (const key of Object.keys(payload)) visit(key);
		}
	}
	// A handle may occur in multiple shells. Restore it before any of them.
	for (const entry of handles.values()) packet.push(entry);
	return packet;
}

// @fa-helper faRevive deps: faWorkerKinds faSharedHandle
/**
 * Fill slots backwards so collection constructors see complete items.
 * A handle starts with local queues and attaches to the sender's memory.
 * @param {any[]} packet
 * @returns {any}
 */
export function faRevive(packet) {
	for (let index = packet.length - 1; index > 0; index--) {
		const entry = packet[index];
		const [kind, payload] = entry;
		const type = faWorkerKinds[kind];
		let value = payload;
		if (type?.prototype[faSharedHandle]) {
			value = new type(payload.argument);
			value.cell = payload.cell;
			if (payload.bytes) value.bytes = payload.bytes;
		} else if (type) {
			value = new type(payload);
		}
		for (let slot = 2; slot < entry.length; slot += 2) {
			const parent = entry[slot];
			const key = entry[slot + 1];
			packet[parent][1][key] = value;
		}
	}
	return packet[0][1][0];
}

// @fa-helper FaWorker deps: faExit faWriteError faShare faRevive
/** A worker: its thread, and the calls sent to it that haven't answered. */
export class FaWorker {
	static faHandle = "Worker";
	/**
	 * Starts the thread of a worker.
	 * @param {any} state the worker's state (copied to its thread)
	 * @param {boolean} walk its type holds what `faShare` sends
	 */
	constructor(state, walk) {
		/** @type {Map<number, (answer: any) => void>} */
		this.calls = new Map();
		/** @type {number} */
		this.next = 0;
		/** @type {number[]} Calls prepared on the worker, awaiting their turn. */
		this.waiting = [];
		this.waitingHead = 0;
		/** @type {number | null} */
		this.active = null;
		this.scheduled = false;
		/** @type {boolean} */
		this.stopping = false;
		/** @type {boolean} */
		this.dead = false;
		/** @type {any} */
		const host = globalThis;
		const threads = host.process?.getBuiltinModule?.("node:worker_threads");
		const url = new URL("./$worker.js", import.meta.url);
		/** @param {any} answer */
		const receive = (answer) => {
			if (answer.stop !== undefined) {
				faWriteError(answer.stop);
				faExit(101);
				host.process?.exit?.(101);
				return;
			}
			const resolve = this.calls.get(answer.id);
			if (this.active === answer.id) this.active = null;
			if (resolve !== undefined) {
				this.calls.delete(answer.id);
				if (answer.walk) {
					if (answer.error) answer.error.fields = faRevive(answer.error.fields);
					else answer.value = faRevive(answer.value);
				}
				resolve(answer);
			}
			this.dispatch();
			this.settled();
		};
		if (threads !== undefined) {
			this.thread = new threads.Worker(url);
			this.thread.on("message", receive);
			this.thread.on("error", (/** @type {any} */ error) => {
				faWriteError(`stop: a worker failed: ${error?.message ?? error}`);
				host.process?.exit?.(101);
			});
		} else {
			this.thread = new host.Worker(url, { type: "module" });
			this.thread.onmessage = (/** @type {any} */ event) => receive(event.data);
		}
		this.thread.postMessage({ kind: 0, state: walk ? faShare(state) : state, walk });
		this.thread.unref?.();
	}

	/**
	 * Sends a call; `answer` receives `{ value }`, `{ error }` or `{ cancelled }`.
	 * @param {string} method `<URL of the module>#<export of the method>`
	 * @param {any[]} args
	 * @param {boolean} walk its types hold what `faShare` sends
	 * @param {(answer: any) => void} answer
	 * @returns {number} the call's id
	 */
	send(method, args, walk, answer) {
		const id = this.next++;
		if (this.dead) {
			answer({ id, cancelled: true });
			return id;
		}
		if (this.calls.size === 0) {
			this.thread.ref?.();
		}
		this.calls.set(id, answer);
		// Snapshot the arguments at the call, but commit execution only at
		// the starter's next microtask and when the previous call has ended.
		this.thread.postMessage({ kind: 1, id, method, args: walk ? faShare(args) : args, walk });
		this.waiting.push(id);
		this.dispatch();
		return id;
	}

	/** Starts the next live call; synchronous cancellation can remove it first. */
	dispatch() {
		if (this.scheduled || this.active !== null || this.dead) return;
		this.scheduled = true;
		queueMicrotask(() => {
			this.scheduled = false;
			if (this.active !== null || this.dead) return;
			while (this.waitingHead < this.waiting.length) {
				const id = this.waiting[this.waitingHead++];
				if (!this.calls.has(id)) continue;
				this.active = id;
				this.thread.postMessage({ kind: 3, id });
				break;
			}
			if (this.waitingHead === this.waiting.length) {
				this.waiting.length = 0;
				this.waitingHead = 0;
			}
		});
	}

	/** @param {number} id The cancelled call, prepared or already running. */
	cancel(id) {
		this.calls.delete(id);
		this.thread.postMessage({ kind: 2, id });
		this.settled();
	}

	/** A call answered: an idle worker lets the process end, a stopped one ends. */
	settled() {
		if (this.calls.size > 0 || this.active !== null) {
			return;
		}
		if (this.stopping) {
			this.terminate();
		} else {
			this.thread.unref?.();
		}
	}

	/** Ends the thread at once; the calls waiting for it are cancelled. */
	terminate() {
		if (this.dead) {
			return;
		}
		this.dead = true;
		this.waiting.length = 0;
		this.thread.terminate();
		const calls = [...this.calls.values()];
		this.calls.clear();
		for (const resolve of calls) {
			resolve({ cancelled: true });
		}
	}
}

// @fa-helper faWorkerError deps: FaError
/**
 * A Fa error thrown by a worker's call, rebuilt on this thread: an instance
 * of its class among `classes` (the errors the method may throw), or of a
 * class of the same name.
 * @param {{ name: string, id?: string, display?: string, fields: Record<string, any> }} error
 * @param {Function[]} classes
 * @returns {any}
 */
export function faWorkerError(error, classes) {
	const identity = error.id ?? error.name;
	/** @type {any} */
	let found =
		classes.find((/** @type {any} */ type) => (type.faId ?? type.faName) === identity) ??
		FaError.types.get(identity);
	if (found === undefined) {
		found = class extends FaError {
			static faName = error.name;
			static faId = identity;
			toString() {
				return error.display ?? super.toString();
			}
		};
	}
	return Object.assign(Object.create(found.prototype), error.fields);
}

// @fa-helper faWorkerAnswer deps: faWorkerError faCancelSignal
/**
 * The outcome of an answered call: its value, or its error thrown.
 * @param {any} answer
 * @param {Function[]} classes
 * @returns {any}
 */
export function faWorkerAnswer(answer, classes) {
	if (answer.cancelled) {
		throw faCancelSignal;
	}
	if (answer.error !== undefined) {
		throw faWorkerError(answer.error, classes);
	}
	return answer.value;
}

// @fa-helper faWorkerCall deps: faWorkerAnswer faAlive
/**
 * `await worker.method(…)`: the call runs on the worker's thread while the
 * other tasks run.
 * @param {FaTask} task
 * @param {FaWorker} worker
 * @param {string} method
 * @param {any[]} args
 * @param {Function[]} classes the errors the method may throw
 * @param {boolean} walk its types hold what `faShare` sends
 * @returns {Promise<any>}
 */
export async function faWorkerCall(task, worker, method, args, classes, walk) {
	/** @type {any} */
	let answer;
	await new Promise((resolve) => {
		const id = worker.send(method, args, walk, (/** @type {any} */ received) => {
			answer = received;
			resolve(undefined);
		});
		task.wake = () => {
			worker.cancel(id);
			resolve(undefined);
		};
		task.where = "a worker";
	});
	task.wake = null;
	faAlive(task);
	return faWorkerAnswer(answer, classes);
}

// @fa-helper faWorkerStart deps: FaTask faWorkerAnswer faSettle
/**
 * `start worker.method(…)`: the message is sent at once (the arguments are
 * copied now), and the task ends with the call's answer.
 * @param {FaTask | null} parent
 * @param {FaWorker} worker
 * @param {string} method
 * @param {any[]} args
 * @param {Function[]} classes
 * @param {boolean} walk
 * @returns {FaTask}
 */
export function faWorkerStart(parent, worker, method, args, classes, walk) {
	const task = new FaTask(parent);
	const id = worker.send(method, args, walk, (/** @type {any} */ answer) => {
		let value;
		try {
			value = faWorkerAnswer(answer, classes);
		} catch (exception) {
			faSettle(task, exception, true);
			return;
		}
		faSettle(task, value, false);
	});
	// cancelled before it ran: the worker skips it
	task.wake = () => {
		worker.cancel(id);
	};
	return task;
}

// @fa-helper faWorkerStop
/**
 * `worker.stop()`: its thread ends once the calls sent are done.
 * @param {FaWorker} worker
 * @returns {void}
 */
export function faWorkerStop(worker) {
	worker.stopping = true;
	worker.settled();
}

// @fa-helper faWorkerServe deps: faIsError FaStop faStopMessage faShare faRevive
/**
 * The thread of a worker (`$worker.js`): initializes the module-level
 * values (`init`), then runs the calls it receives one at a time.
 * @param {() => void} init
 * @returns {void}
 */
export function faWorkerServe(init) {
	/** @type {any} */
	const host = globalThis;
	const threads = host.process?.getBuiltinModule?.("node:worker_threads");
	const port = threads !== undefined ? threads.parentPort : host;
	/** @type {Map<string, any>} the modules of the methods called */
	const modules = new Map();
	/** @type {any} */
	let state;
	/** @type {Set<number>} */
	const cancelled = new Set();
	/** @type {Map<number, any>} Argument snapshots awaiting a commit from the caller. */
	const prepared = new Map();
	/** @type {number | null} */
	let executing = null;
	/** @type {Promise<void>} */
	let line = Promise.resolve();
	/** @param {any} message */
	const run = async (message) => {
		if (message.kind === 0) {
			init();
			state = message.walk ? faRevive(message.state) : message.state;
			return;
		}
		const id = message.id;
		if (cancelled.delete(id)) {
			port.postMessage({ id, cancelled: true });
			return;
		}
		// `<URL of the module>#<export of the method>`
		const split = message.method.lastIndexOf("#");
		const url = message.method.slice(0, split);
		const name = message.method.slice(split + 1);
		let module = modules.get(url);
		if (module === undefined) {
			module = await import(url);
			modules.set(url, module);
		}
		if (cancelled.delete(id)) {
			port.postMessage({ id, cancelled: true });
			return;
		}
		const method = module[`${name}$sync`] ?? module[name];
		const walk = message.walk;
		try {
			// a method without a synchronous instance on this target (it awaits
			// what only async code can): its Promise API, run on this thread
			let value = method(state, ...(walk ? faRevive(message.args) : message.args));
			if (value instanceof Promise) {
				value = await value;
			}
			port.postMessage({ id, value: walk ? faShare(value) : value, walk });
		} catch (exception) {
			if (faIsError(exception)) {
				const error = /** @type {any} */ (exception);
				const fields = walk ? faShare({ ...error }) : { ...error };
				port.postMessage({
					id,
					walk,
					error: {
						name: error.constructor.faName,
						id: error[Symbol.for("fa.error.type")],
						display: error.toString(),
						fields,
					},
				});
			} else if (exception instanceof FaStop) {
				port.postMessage({ id, stop: faStopMessage(exception) });
			} else if (exception instanceof RangeError) {
				port.postMessage({ id, stop: "stop: stack overflow" });
			} else {
				throw exception;
			}
		}
	};
	/** @param {any} message */
	const receive = (message) => {
		if (message.kind === 1) {
			prepared.set(message.id, message);
			return;
		}
		if (message.kind === 2) {
			if (!prepared.delete(message.id) && executing === message.id) cancelled.add(message.id);
			return;
		}
		if (message.kind === 3) {
			const call = prepared.get(message.id);
			prepared.delete(message.id);
			if (call !== undefined) {
				executing = message.id;
				line = line.then(async () => {
					try {
						await run(call);
					} finally {
						executing = null;
						cancelled.delete(message.id);
					}
				});
			}
			return;
		}
		line = line.then(() => run(message));
	};
	if (threads !== undefined) {
		port.on("message", receive);
	} else {
		host.onmessage = (/** @type {any} */ event) => receive(event.data);
	}
}

// @fa-helper FaWorkerPool deps: FaWorker
/** A worker pool: its workers, the free ones, and the works waiting for one. */
export class FaWorkerPool {
	static faHandle = "WorkerPool";
	/**
	 * @param {number} count
	 * @param {any} state copied into each worker
	 * @param {number | undefined} maxQueueSize
	 * @param {number | undefined} timeout milliseconds
	 * @param {boolean} walk the state's type holds what `faShare` sends
	 */
	constructor(count, state, maxQueueSize, timeout, walk) {
		/** @type {any} */
		this.state = state;
		this.walk = walk;
		/** @type {number} */
		this.maxQueueSize = maxQueueSize ?? Infinity;
		/** @type {number | undefined} */
		this.timeout = timeout;
		/** @type {FaWorker[]} */
		this.workers = [];
		/** @type {FaWorker[]} */
		this.free = [];
		/** @type {Array<() => void>} the works waiting for a worker */
		this.queue = [];
		/** @type {Array<() => void>} the submitters waiting for room */
		this.waiting = [];
		/** Places reserved for submitters that have not resumed yet. */
		this.granted = 0;
		/** @type {boolean} */
		this.closed = false;
		for (let index = 0; index < count; index++) {
			const worker = new FaWorker(state, walk);
			this.workers.push(worker);
			this.free.push(worker);
		}
	}

	/** Reserve one available place before a job can submit more work. */
	grantRoom() {
		if (!this.closed && this.queue.length + this.granted < this.maxQueueSize) {
			this.waiting.shift()?.();
		}
	}
}

// @fa-helper faPoolSubmit deps: FaWorker FaTask WorkerTimeout faAlive faCallValue faRunTask faWhenDone faEnd faRemove
/**
 * `await pool.submit(work)`: waits while the queue is full, then gives the
 * task of the work, which runs once a worker is free.
 * @param {FaTask} task
 * @param {FaWorkerPool} pool
 * @param {Function} work an `async (worker) => …` function value
 * @returns {Promise<FaTask>}
 */
export async function faPoolSubmit(task, pool, work) {
	// Even with spare room, enter behind earlier grants in resumption order.
	if (pool.granted > 0 || pool.queue.length >= pool.maxQueueSize) {
		faAlive(task);
		await new Promise((resolve) => {
			let granted = false;
			const grant = () => {
				granted = true;
				pool.granted++;
				resolve(undefined);
			};
			task.wake = () => {
				if (granted) {
					pool.granted--;
					pool.grantRoom();
				} else {
					faRemove(pool.waiting, grant);
					resolve(undefined);
				}
			};
			task.where = "WorkerPool.submit";
			pool.waiting.push(grant);
			pool.grantRoom();
		});
		task.wake = null;
		faAlive(task);
		pool.granted--;
	}
	const job = new FaTask(task);
	const dispatch = () => {
		while (pool.free.length > 0 && pool.queue.length > 0) {
			const next = /** @type {() => void} */ (pool.queue.shift());
			pool.grantRoom();
			next();
		}
	};
	const start = () => {
		job.wake = null;
		const worker = /** @type {FaWorker} */ (pool.free.pop());
		/** @type {ReturnType<typeof setTimeout> | undefined} */
		let timer;
		const release = () => {
			if (timer !== undefined) {
				clearTimeout(timer);
			}
			if (!worker.dead) {
				pool.free.push(worker);
				if (pool.closed) {
					worker.stopping = true;
					worker.settled();
				}
			}
			dispatch();
		};
		if (pool.timeout !== undefined) {
			timer = setTimeout(() => {
				if (job.state !== 0) {
					return;
				}
				// the work took too long: its worker is replaced
				const index = pool.workers.indexOf(worker);
				const fresh = new FaWorker(pool.state, pool.walk);
				pool.workers[index] = fresh;
				pool.free.push(fresh);
				// its call waiting for the old thread ends (cancelled)
				worker.terminate();
				job.wake = null;
				job.state = 1;
				job.failed = true;
				job.error = new WorkerTimeout();
				faEnd(job);
			}, pool.timeout);
		}
		faWhenDone(job, release);
		faRunTask(job, (/** @type {FaTask} */ self) => faCallValue(self, work, worker), [], true);
	};
	pool.queue.push(start);
	if (pool.free.length === 0) {
		job.wake = () => {
			faRemove(pool.queue, start);
			pool.grantRoom();
		};
	}
	dispatch();
	return job;
}

// @fa-helper faPoolShutdown
/**
 * `pool.shutdown()`: the workers end once the works sent to them are done;
 * the works still queued are cancelled.
 * @param {FaWorkerPool} pool
 * @returns {void}
 */
export function faPoolShutdown(pool) {
	pool.closed = true;
	pool.queue = [];
	for (const worker of pool.free) {
		worker.stopping = true;
		worker.settled();
	}
}
