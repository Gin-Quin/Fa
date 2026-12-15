// Tasks on JavaScript (design/async.md §4): start, await, cancellation,
// combinators, and the waits of mutexes and channels.

import { describe, expect, test } from "bun:test";

import { FaChannel, FaMutex, faUnlock } from "./concurrency.js";
import { faRunTests } from "./main.js";
import { FaStop } from "./stops.js";
import {
	Cancelled,
	ChannelClosed,
	faAsyncOnlyValue,
	faAsyncValue,
	faBindGenerics,
	faCallValue,
	faCancel,
	faCancelSignal,
	faCombine,
	faCoop,
	faFinished,
	faJoin,
	faLock,
	faLockNow,
	faOwnResult,
	faReceive,
	faReceiveNow,
	faResult,
	faSched,
	faSend,
	faSendNow,
	faSettle,
	faSleep,
	faStart,
	faStartValue,
	FaTask,
	faTestTask,
	faWaiting,
	faWaitShared,
	faYield,
} from "./tasks.js";
import { faRevive, faShare } from "./workers.js";

/** A root task, for the code of a test. */
function root() {
	return new FaTask(null);
}

test("async-only method values retain independent task-first entries", async () => {
	const task = root();
	const first = faAsyncOnlyValue((received, value) => {
		expect(received).toBe(task);
		return value + 1;
	});
	const second = faAsyncOnlyValue((received, value) => {
		expect(received).toBe(task);
		return value + 2;
	});
	expect(first).not.toBe(second);
	expect(await faCallValue(task, first, 10)).toBe(11);
	expect(await faCallValue(task, second, 10)).toBe(12);
	expect(await faCallValue(task, first, 20)).toBe(21);
	expect(() => first()).toThrow(FaStop);
});

describe("start and await", () => {
	test("a started task begins in a microtask, not at once", async () => {
		const self = root();
		const order = [];
		const task = faStart(self, async () => {
			order.push("task");
			return 42;
		});
		order.push("starter");
		expect(await faJoin(self, task)).toBe(42);
		expect(order).toEqual(["starter", "task"]);
	});

	test("an error is stored, then thrown by the await", async () => {
		const self = root();
		const error = new ChannelClosed();
		const task = faStart(self, async () => {
			throw error;
		});
		await expect(faJoin(self, task)).rejects.toBe(error);
	});

	test("tasks take turns at their yields", async () => {
		const self = root();
		const order = [];
		/** @param {FaTask} task @param {string} name */
		const count = async (task, name) => {
			for (let round = 1; round <= 3; round += 1) {
				order.push(`${name}${round}`);
				await faYield(task);
			}
		};
		const a = faStart(self, count, "a");
		const b = faStart(self, count, "b");
		await faJoin(self, a);
		await faJoin(self, b);
		expect(order).toEqual(["a1", "b1", "a2", "b2", "a3", "b3"]);
	});

	test("a blocking start runs at once and gives a finished task", () => {
		const task = faFinished((x) => x + 1, 1);
		expect(task.state).toBe(1);
		expect(faResult(task)).toBe(2);
	});
});

describe("cancellation", () => {
	test("cancel ends the wait at once, and a later await throws Cancelled", async () => {
		const self = root();
		let finallyRan = false;
		const task = faStart(self, async (/** @type {FaTask} */ task) => {
			try {
				await faSleep(task, 10_000);
			} finally {
				finallyRan = true;
			}
		});
		await faYield(self);
		faCancel(task);
		expect(task.state).toBe(2);
		await expect(faJoin(self, task)).rejects.toBeInstanceOf(Cancelled);
		await faYield(self);
		expect(finallyRan).toBe(true);
	});

	test("cancelling a task cancels the tasks it owns", async () => {
		const self = root();
		/** @type {FaTask | undefined} */
		let inner;
		const outer = faStart(self, async (/** @type {FaTask} */ task) => {
			inner = faStart(task, async (/** @type {FaTask} */ task) => faSleep(task, 10_000));
			await faJoin(task, inner);
		});
		await faYield(self);
		await faYield(self);
		faCancel(outer);
		expect(inner?.state).toBe(2);
	});

	test("a task started by a cancelled task is cancelled before its first turn", async () => {
		const self = root();
		let ran = false;
		faCancel(self);
		const after = faStart(self, async () => {
			ran = true;
		});
		await faYield(root());
		expect(after.state).toBe(2);
		expect(ran).toBe(false);
	});

	test("tasks a cancelled task combines are cancelled before their first turn", async () => {
		const self = root();
		let ran = false;
		faCancel(self);
		const first = faStart(self, async () => {
			ran = true;
		});
		const join = faCombine(self, [first], 0);
		await faYield(root());
		expect(join.state).toBe(2);
		expect(first.state).toBe(2);
		expect(ran).toBe(false);
	});

	test("the waits throw the cancel signal when they resume", async () => {
		const self = root();
		const sleeping = faSleep(self, 10_000);
		faCancel(self);
		await expect(sleeping).rejects.toBe(faCancelSignal);
	});
});

describe("cancellation before a wait", () => {
	test("an await releases its parentless operand before yielding or subscribing", async () => {
		const self = root();
		faCancel(self);
		const pending = root();
		const drops = [];
		const finished = faOwnResult(
			faFinished(() => 7),
			(value) => drops.push(value),
		);
		const waits = [faJoin(self, pending), faJoin(self, finished)];
		expect(pending.state).toBe(2);
		expect(pending.waiters).toBeNull();
		expect(drops).toEqual([7]);
		for (const wait of waits) {
			await expect(wait).rejects.toBe(faCancelSignal);
		}
		expect(drops).toEqual([7]);
	});

	test("no timer, receiver or contended lock is registered", async () => {
		const self = root();
		faCancel(self);
		const channel = new FaChannel(1);
		const mutex = new FaMutex(42);
		const guard = mutex.tryLock();
		const sleeping = faSleep(self, 0);
		expect(self.wake).toBeNull();
		await expect(sleeping).rejects.toBe(faCancelSignal);
		const receiving = faReceive(self, channel, "here");
		expect(channel.receivers).toHaveLength(0);
		await expect(receiving).rejects.toBe(faCancelSignal);
		const locking = faLock(self, mutex, "here");
		expect(mutex.waiters).toHaveLength(0);
		await expect(locking).rejects.toBe(faCancelSignal);
		faUnlock(guard);
		const next = mutex.tryLock();
		expect(next?.value).toBe(42);
		faUnlock(next);
	});

	test("shared operations try first and stop before waiting for a change", async () => {
		const self = root();
		faCancel(self);
		const channel = new FaChannel(1);
		channel.share();
		await faSend(self, channel, 42, "here");
		expect(await faReceive(self, channel, "here")).toBe(42);
		const receiving = faReceive(self, channel, "here");
		expect(self.wake).toBeNull();
		await expect(receiving).rejects.toBe(faCancelSignal);
		channel.close();
		expect(await faReceive(self, channel, "here")).toBeUndefined();
		await expect(faSend(self, channel, 1, "here")).rejects.toBeInstanceOf(ChannelClosed);
		const mutex = new FaMutex(42);
		mutex.share();
		const guard = faLockNow(mutex);
		expect(guard.value).toBe(42);
		const locking = faLock(self, mutex, "here");
		expect(self.wake).toBeNull();
		await expect(locking).rejects.toBe(faCancelSignal);
		faUnlock(guard);
	});

	test("ready operations commit even when the budget forces a yield", async () => {
		const self = root();
		faCancel(self);
		const channel = new FaChannel(1);
		const mutex = new FaMutex(42);
		const { resolutions } = faSched;
		try {
			faSched.resolutions = 126;
			const guard = faLockNow(mutex);
			expect(guard.value).toBe(42);
			faUnlock(guard);
			expect(faSendNow(channel, 7)).toBe(false);
			await expect(faSend(self, channel, 7, "here")).rejects.toBe(faCancelSignal);
			expect(channel.tryReceive()).toBe(7);
			channel.trySend(42);
			faSched.resolutions = 127;
			expect(faReceiveNow(channel)).toBe(faWaiting);
			await expect(faReceive(self, channel, "here")).rejects.toBe(faCancelSignal);
			expect(channel.tryReceive()).toBeUndefined();
			channel.close();
			await expect(faSend(self, channel, 1, "here")).rejects.toBeInstanceOf(ChannelClosed);
			expect(faReceiveNow(channel)).toBeUndefined();
		} finally {
			faSched.resolutions = resolutions;
		}
	});

	test("only an actual loop yield stops the task, and a yield spends no further budget", async () => {
		const self = root();
		faCancel(self);
		const { turn, resolutions, n } = faSched;
		try {
			faSched.turn = Infinity;
			await faCoop(self);
			faSched.turn = Math.max(0, performance.now() - 10);
			faSched.resolutions = 127;
			await expect(faCoop(self)).rejects.toBe(faCancelSignal);
			expect(faSched.resolutions).toBe(127);
			await expect(faYield(self)).rejects.toBe(faCancelSignal);
			expect(faSched.resolutions).toBe(127);
		} finally {
			Object.assign(faSched, { turn, resolutions, n });
		}
	});
});

describe("ownership of task results", () => {
	test("a cancelled wait releases a ready join it never took", async () => {
		const self = root();
		const drops = [];
		const ready = faOwnResult(
			faFinished(() => 7),
			(value) => drops.push(value),
		);
		const group = faOwnResult(faCombine(self, [ready], 1), (value) => drops.push(value));
		const waiting = faJoin(self, group);
		faCancel(self);
		await expect(waiting).rejects.toBe(faCancelSignal);
		expect(drops).toEqual([7]);
	});

	test("a late success after cancellation has no receiver", () => {
		const drops = [];
		const task = faOwnResult(root(), (value) => drops.push(value));
		faCancel(task);
		faSettle(task, 8, false);
		faCancel(task);
		expect(drops).toEqual([8]);
	});

	test("a failed task never passes its error to the success cleanup", () => {
		const drops = [];
		const error = new ChannelClosed();
		const task = faOwnResult(root(), (value) => drops.push(value));
		faSettle(task, error, true);
		expect(() => faResult(task)).toThrow(ChannelClosed);
		faCancel(task);
		expect(drops).toEqual([]);
	});
});

describe("combinators", () => {
	test("all gives every result in order, any the first, settled every outcome", async () => {
		const self = root();
		/** @param {FaTask} task @param {number} value @param {number} delay */
		const later = async (task, value, delay) => {
			await faSleep(task, delay);
			if (value < 0) {
				throw new ChannelClosed();
			}
			return value;
		};
		const all = faCombine(self, [faStart(self, later, 1, 20), faStart(self, later, 2, 5)], 0);
		expect(await faJoin(self, all)).toEqual([1, 2]);
		const losers = [faStart(self, later, 3, 50), faStart(self, later, 4, 1)];
		expect(await faJoin(self, faCombine(self, losers, 1))).toBe(4);
		expect(losers[0].state).toBe(2);
		const settled = faCombine(self, [faStart(self, later, 5, 1), faStart(self, later, -1, 1)], 2);
		const outcomes = await faJoin(self, settled);
		expect(outcomes[0]).toBe(5);
		expect(outcomes[1]).toBeInstanceOf(ChannelClosed);
	});

	test("all fails with the first error and cancels the others", async () => {
		const self = root();
		const slow = faStart(self, async (/** @type {FaTask} */ task) => faSleep(task, 10_000));
		const failing = faStart(self, async () => {
			throw new ChannelClosed();
		});
		await expect(faJoin(self, faCombine(self, [slow, failing], 0))).rejects.toBeInstanceOf(
			ChannelClosed,
		);
		expect(slow.state).toBe(2);
	});
});

describe("channels and mutexes", () => {
	test("a value sent to a waiting receiver is handed over", async () => {
		const self = root();
		const channel = new FaChannel(1);
		const receiving = faStart(self, async (/** @type {FaTask} */ task) =>
			faReceive(task, channel, "here"),
		);
		await faYield(self);
		await faSend(self, channel, "value", "here");
		expect(channel.items.length - channel.head).toBe(0);
		expect(await faJoin(self, receiving)).toBe("value");
	});

	test("senders wait while the channel is full, in order", async () => {
		const self = root();
		const channel = new FaChannel(1);
		const sending = [1, 2, 3].map((value) =>
			faStart(self, async (/** @type {FaTask} */ task) => faSend(task, channel, value, "here")),
		);
		await faYield(self);
		await faYield(self);
		const received = [];
		for (let index = 0; index < 3; index += 1) {
			received.push(await faReceive(self, channel, "here"));
		}
		expect(received).toEqual([1, 2, 3]);
		for (const task of sending) {
			await faJoin(self, task);
		}
	});

	test("closing a channel ends its waits", async () => {
		const self = root();
		const channel = new FaChannel(1);
		const receiving = faStart(self, async (/** @type {FaTask} */ task) =>
			faReceive(task, channel, "here"),
		);
		await faYield(self);
		channel.close();
		expect(await faJoin(self, receiving)).toBeUndefined();
		await expect(faSend(self, channel, 1, "here")).rejects.toBeInstanceOf(ChannelClosed);
	});

	test("a mutex hands its lock over in order", async () => {
		const self = root();
		const mutex = new FaMutex({ order: "" });
		/** @param {FaTask} task @param {string} name */
		const visit = async (task, name) => {
			const guard = (await faLock(task, mutex, "here")).take();
			try {
				guard.value.order += name;
				await faYield(task);
			} finally {
				faUnlock(guard);
			}
		};
		const tasks = ["a", "b", "c"].map((name) => faStart(self, visit, name));
		await faJoin(self, faCombine(self, tasks, 0));
		expect(mutex.value.order).toBe("abc");
		expect(mutex.locked).toBe(false);
	});
});

describe("lock delivery", () => {
	for (const when of ["queued", "granted", "resolved", "taken"]) {
		test(`withdrawal when ${when} preserves the next grant`, async () => {
			const mutex = new FaMutex(42);
			const held = mutex.tryLock();
			const owner = root();
			const first = new FaTask(owner);
			const waiting = faLock(first, mutex, "first");
			const successor = faLock(root(), mutex, "second");
			if (when === "queued") faCancel(first);
			faUnlock(held);
			if (when === "resolved") await waiting;
			const taken = when === "taken" ? (await waiting).take() : undefined;
			faCancel(owner);
			faCancel(first);
			if (taken) {
				expect(taken.value).toBe(42);
				expect(mutex.waiters).toHaveLength(1);
				faUnlock(taken);
			} else {
				expect(mutex.waiters).toHaveLength(0);
				await expect(waiting.then((wait) => wait.take())).rejects.toBe(faCancelSignal);
			}
			expect(mutex.tryLock()).toBeUndefined();
			const guard = (await successor).take();
			expect(guard.value).toBe(42);
			faUnlock(guard);
			expect(mutex.locked).toBe(false);
		});
	}

	for (const failed of [false, true]) {
		test(`a stale delivery releases only its own grant (failed: ${failed})`, async () => {
			const mutex = new FaMutex(42);
			const held = mutex.tryLock();
			const task = root();
			const waiting = faLock(task, mutex, "here");
			faUnlock(held);
			const next = failed ? null : () => {};
			task.wake = next;
			task.failed = failed;
			task.state = failed ? 1 : 0;
			await expect(waiting.then((wait) => wait.take())).rejects.toBe(faCancelSignal);
			expect(task.wake).toBe(next);
			expect(mutex.locked).toBe(false);
		});
	}

	test("shared retries check cancellation before acquiring and protect delivery", async () => {
		const mutex = new FaMutex(42);
		mutex.share();
		/** @type {any} */
		const atomics = Atomics;
		const waitAsync = atomics.waitAsync;
		try {
			for (const when of ["retry", "replaced", "grant", "fallback"]) {
				const task = root();
				const held = mutex.tryLock();
				expect(faLockNow(mutex)).toBe(faWaiting);
				faUnlock(held); // word changed between the quick attempt and waitAsync
				if (when === "fallback") delete atomics.waitAsync;
				const waiting = faLock(task, mutex, "here");
				if (when === "retry" || when === "replaced") {
					const next = () => {};
					if (when === "replaced") task.wake = next;
					else {
						await Promise.resolve();
						faCancel(task);
					}
					await expect(waiting).rejects.toBe(faCancelSignal);
					if (when === "replaced") expect(task.wake).toBe(next);
				} else {
					const delivery = await waiting;
					expect(mutex.tryLock()).toBeUndefined();
					faCancel(task);
					await expect(Promise.resolve().then(delivery.take)).rejects.toBe(faCancelSignal);
				}
				const next = mutex.tryLock();
				expect(next?.value).toBe(42);
				faUnlock(next);
			}
		} finally {
			atomics.waitAsync = waitAsync;
		}
	});

	for (const when of ["held", "queued", "granted", "resolved", "cancelled", "last"]) {
		test(`sharing a lock preserves local grants and writes (${when})`, async () => {
			const mutex = new FaMutex(42);
			const held = mutex.tryLock();
			const first = root();
			const waiting = faLock(first, mutex, "first");
			const next = when === "last" ? null : faLock(root(), mutex, "second");
			if (when === "cancelled") faCancel(first);
			if (when !== "granted" && when !== "resolved") mutex.share();
			if (when === "queued") faCancel(first);
			held.value += 1;
			faUnlock(held);
			if (when === "resolved") await waiting;
			const remote = faRevive(structuredClone(faShare(mutex)));
			const forwarded = faRevive(structuredClone(faShare(remote)));
			expect(forwarded.tryLock()).toBeUndefined();
			if (when === "held") {
				const guard = (await waiting).take();
				expect(guard.value).toBe(43);
				guard.value += 1;
				faUnlock(guard);
			} else {
				faCancel(first);
				faCancel(first);
				await expect(waiting.then((wait) => wait.take())).rejects.toBe(faCancelSignal);
			}
			if (next) {
				expect(mutex.tryLock()).toBeUndefined();
				expect(remote.tryLock()).toBeUndefined();
				const guard = (await next).take();
				expect(guard.value).toBe(when === "held" ? 44 : 43);
				guard.value = 45;
				faUnlock(guard);
			}
			const writer = forwarded.tryLock();
			expect(writer.value).toBe(next ? 45 : 43);
			writer.value = 46;
			faUnlock(writer);
			const final = mutex.tryLock();
			expect(final?.value).toBe(46);
			faUnlock(final);
		});
	}

	for (const shared of [false, true]) {
		test(`budget yield and self-cancellation (shared: ${shared})`, async () => {
			const { resolutions } = faSched;
			try {
				for (const when of ["before", "during", "keep"]) {
					const task = root();
					const mutex = new FaMutex(42);
					if (shared) mutex.share();
					if (when === "before") faCancel(task);
					faSched.resolutions = 126;
					const ready = faLockNow(mutex);
					expect(ready.value).toBe(42);
					faUnlock(ready);
					expect(faSched.resolutions).toBe(127);
					expect(faLockNow(mutex)).toBe(faWaiting);
					let yielded = false;
					setImmediate(() => (yielded = true));
					const waiting = faLock(task, mutex, "here");
					if (when !== "before") {
						expect(faSched.resolutions).toBe(0);
						expect(mutex.tryLock()).toBeUndefined();
						mutex.share();
					}
					if (when === "during") faCancel(task);
					if (when === "keep") {
						faUnlock((await waiting).take());
						expect(yielded).toBe(true);
					} else {
						const available = mutex.tryLock();
						await expect(waiting.then((wait) => wait.take())).rejects.toBe(faCancelSignal);
						expect(available?.value).toBe(42);
						faUnlock(available);
					}
					const free = mutex.tryLock();
					expect(free?.value).toBe(42);
					faUnlock(free);
				}
			} finally {
				faSched.resolutions = resolutions;
			}
		});
	}
});

describe("the coop budget", () => {
	test("128 awaits without waiting give the thread back with a macrotask", async () => {
		const self = root();
		let fired = false;
		setImmediate(() => {
			fired = true;
		});
		faSched.resolutions = 0;
		for (let index = 0; index < 130 && !fired; index += 1) {
			await faYield(self);
		}
		expect(fired).toBe(true);
	});
});

describe("tests that await", () => {
	test("run one after the other as tasks; a failed assert fails only its test", async () => {
		/** @type {string[]} */
		const order = [];
		const tests = [
			{
				name: "first",
				file: "a.test.fa",
				line: 1,
				modifier: undefined,
				async: true,
				run: async (/** @type {FaTask} */ task) => {
					order.push("first starts");
					await faYield(task);
					order.push("first ends");
				},
			},
			{
				name: "failing",
				file: "a.test.fa",
				line: 2,
				modifier: undefined,
				async: true,
				run: async (/** @type {FaTask} */ task) => {
					await faYield(task);
					throw new FaStop("assertion failed: x == 1", "a.test.fa:2:1");
				},
			},
			{
				name: "blocking",
				file: "a.test.fa",
				line: 3,
				modifier: undefined,
				run: () => order.push("blocking"),
			},
		];
		const code = await faRunTests([["a.test", tests]], () => {}, faTestTask);
		expect(code).toBe(1);
		expect(order).toEqual(["first starts", "first ends", "blocking"]);
	});
});

describe("values of async functions", () => {
	test("an awaited value runs its async instance, a blocking call the other", async () => {
		const self = root();
		const value = faAsyncValue(
			(/** @type {number} */ x) => `sync ${x}`,
			async (/** @type {FaTask} */ task, /** @type {number} */ x) => {
				await faYield(task);
				return `async ${x}`;
			},
		);
		expect(await faCallValue(self, value, 1)).toBe("async 1");
		expect(value(2)).toBe("sync 2");
		expect(await faCallValue(self, (/** @type {number} */ x) => x + 1, 2)).toBe(3);
	});

	test("a started value waits for its turn", async () => {
		const self = root();
		/** @type {string[]} */
		const order = [];
		const value = faAsyncValue(
			() => order.push("sync"),
			async () => {
				order.push("async");
				return 7;
			},
		);
		const task = faStartValue(self, value);
		order.push("starter");
		expect(await faJoin(self, task)).toBe(7);
		expect(order).toEqual(["starter", "async"]);
	});
});

describe("faWaitShared", () => {
	/**
	 * A task that waits for a shared word, which another "thread" changes
	 * and notifies a little later.
	 * @returns {Promise<number>} how long it waited, in milliseconds
	 */
	const waitForChange = async () => {
		const cell = new Int32Array(new SharedArrayBuffer(4));
		const task = new FaTask(null);
		setTimeout(() => {
			Atomics.store(cell, 0, 1);
			Atomics.notify(cell, 0);
		}, 5);
		const start = performance.now();
		await faWaitShared(task, cell, 0, 0, "test", 0);
		expect(Atomics.load(cell, 0)).toBe(1);
		return performance.now() - start;
	};

	test("wakes when the word is notified (Atomics.waitAsync)", async () => {
		expect(await waitForChange()).toBeLessThan(500);
	});

	test("without Atomics.waitAsync, a timer tries again", async () => {
		/** @type {any} */
		const atomics = Atomics;
		const waitAsync = atomics.waitAsync;
		delete atomics.waitAsync;
		try {
			const cell = new Int32Array(new SharedArrayBuffer(4));
			const task = new FaTask(null);
			let attempts = 0;
			setTimeout(() => Atomics.store(cell, 0, 1), 5);
			while (Atomics.load(cell, 0) === 0) {
				await faWaitShared(task, cell, 0, 0, "test", attempts);
				attempts += 1;
			}
			expect(attempts).toBeGreaterThan(0);
		} finally {
			atomics.waitAsync = waitAsync;
		}
	});

	test("a cancelled task stops waiting", async () => {
		const cell = new Int32Array(new SharedArrayBuffer(4));
		const task = new FaTask(null);
		const waiting = faWaitShared(task, cell, 0, 0, "test", 0);
		task.state = 2;
		task.wake?.();
		await expect(waiting).rejects.toBe(faCancelSignal);
	});

	test("a cancelled waiter doesn't keep the program alive", () => {
		const script = `
			import { FaTask, faWaitShared } from "${import.meta.dir}/tasks.js";
			const task = new FaTask(null);
			const cell = new Int32Array(new SharedArrayBuffer(4));
			const waiting = faWaitShared(task, cell, 0, 0, "test", 0).catch(() => {});
			task.state = 2;
			task.wake();
			await waiting;
		`;
		const start = performance.now();
		const result = Bun.spawnSync([process.execPath, "-e", script]);
		expect(result.exitCode).toBe(0);
		expect(performance.now() - start).toBeLessThan(800);
	});
});

describe("generic function conversion", () => {
	test("binds capabilities before visible arguments", () => {
		const identity = (_count, value) => value;
		const converted = faBindGenerics(identity, 3);
		expect(["Ada", "Alan"].map(converted)).toEqual(["Ada", "Alan"]);
		const place = { value: 7 };
		expect(converted(place)).toBe(place);
	});
	test("preserves the asynchronous task-first entry", async () => {
		const calls = [];
		const original = faAsyncValue(
			(_count, value) => value,
			async (task, count, value) => {
				calls.push([task, count, value]);
				return value;
			},
		);
		const converted = faBindGenerics(original, 3);
		const task = root();
		expect(converted(9)).toBe(9);
		expect(await converted.$async(task, 11)).toBe(11);
		expect(calls).toEqual([[task, 3, 11]]);
	});
});
