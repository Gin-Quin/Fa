import { expect, test } from "bun:test";

import { faAsyncOnlyValue, faCancel, faJoin, faStart, FaTask, faTestTask } from "./tasks.js";
import * as workers from "./workers.js";

// Connect the real endpoints, holding replies and pool timers for explicit delivery.
class Thread {
	answer = Promise.withResolvers();
	withdrawals = 0;
	constructor() {
		threads.parentPort = {
			on: (_, receive) => {
				this.postMessage = (message) => {
					if (message.kind === 2) this.withdrawals++;
					receive(structuredClone(message));
				};
			},
			postMessage: (message) => this.answer.resolve(structuredClone(message)),
		};
		workers.faWorkerServe(() => {});
	}
	async take() {
		const answer = await this.answer.promise;
		this.answer = Promise.withResolvers();
		return answer;
	}
	on(event, receive) {
		if (event === "message") this.receive = receive;
	}
	terminate() {}
}
const threads = { Worker: Thread };
const method = (source) => "data:text/javascript;base64," + btoa(source) + "#next";
const next = method("export function next(state){return ++state.count}");
const call = (name) =>
	faAsyncOnlyValue((task, worker) => workers.faWorkerCall(task, worker, name, [], [], false));

function scenario(name, count, timeout, run, limit = 1) {
	test(name, async () => {
		const { getBuiltinModule } = process;
		const { setTimeout, clearTimeout } = globalThis;
		const timers = new Set();
		process.getBuiltinModule = (name) =>
			name === "node:worker_threads" ? threads : getBuiltinModule(name);
		globalThis.setTimeout = (expire) => timers.add(expire) && expire;
		globalThis.clearTimeout = (expire) => timers.delete(expire);
		try {
			const pool = new workers.FaWorkerPool(count, { count: 0 }, limit, timeout, false);
			await faTestTask((root) => {
				const submit = (work) => workers.faPoolSubmit(root, pool, work);
				return run(pool, pool.workers.at(-1), submit, root, timers);
			});
		} finally {
			process.getBuiltinModule = getBuiltinModule;
			Object.assign(globalThis, { setTimeout, clearTimeout });
		}
	});
}

const turn = () => new Promise((resolve) => setImmediate(resolve));

for (const parent of [false, true]) {
	for (const order of ["held", "cancel busy", "selected"]) {
		const name = `withdraw nested submit by ${parent ? "parent" : "job"} (${order})`;
		scenario(name, 1, undefined, async (pool, worker, submit, root) => {
			const busy = await submit(call(next));
			const reply = await worker.thread.take();
			const outer = new workers.FaWorkerPool(1, {}, 1, undefined, false);
			const owner = new FaTask(root);
			const ran = [];
			const offer = async (task, label) => {
				const job = await workers.faPoolSubmit(task, pool, () => {
					ran.push(label);
					return 43;
				});
				return faJoin(task, job);
			};
			let arrival;
			const queued = await submit(() => {
				ran.push("B");
				if (order === "selected") faCancel(parent ? owner : waiting);
				if (order === "selected") arrival = submit(() => ran.push("E"));
				return 42;
			});
			const work = faAsyncOnlyValue((task) => offer(task, "C"));
			const waiting = await workers.faPoolSubmit(owner, outer, work);
			const survivor = faStart(root, offer, "D");
			await turn();
			expect(pool.waiting).toHaveLength(2);
			if (order !== "selected") faCancel(parent ? owner : waiting);
			if (order === "cancel busy") faCancel(busy);
			worker.thread.receive(reply);
			await turn();
			expect(ran).toEqual(order === "selected" ? ["B", "D", "E"] : ["B", "D"]);
			expect(worker.thread.withdrawals).toBe(order === "cancel busy" ? 1 : 0);
			expect(waiting.state).toBe(2);
			expect(await faJoin(root, queued)).toBe(42);
			expect(await faJoin(root, survivor)).toBe(43);
			if (arrival) expect(await faJoin(root, await arrival)).toBe(3);
			expect(pool.waiting).toHaveLength(0);
			workers.faPoolShutdown(outer);
			workers.faPoolShutdown(pool);
		});
	}
}

scenario("withdraw consecutive grants", 1, undefined, async (pool, worker, submit, root) => {
	const busy = await submit(call(next));
	const reply = await worker.thread.take();
	const ran = [];
	const queued = await submit(() => ran.push(0));
	const admitted = [];
	const offer = async (task, number) => {
		const job = await workers.faPoolSubmit(task, pool, () => ran.push(number));
		admitted.push(number);
		return faJoin(task, job);
	};
	const [first, second, third] = [1, 2, 3, 4].map((number) => faStart(root, offer, number));
	await turn();
	faCancel(second);
	expect(pool.waiting).toHaveLength(3);
	faCancel(queued);
	faCancel(first);
	faCancel(third);
	const last = submit(() => ran.push(5));
	await turn();
	expect(admitted).toEqual([4]);
	expect(pool.queue).toHaveLength(1);
	expect(pool.waiting).toHaveLength(1);
	expect(ran).toEqual([]);
	worker.thread.receive(reply);
	await turn();
	expect(ran).toEqual([4, 5]);
	expect(await faJoin(root, busy)).toBe(1);
	expect(await faJoin(root, await last)).toBe(2);
	expect(pool.free).toEqual([worker]);
	workers.faPoolShutdown(pool);
});

scenario(
	"two places preserve order across new arrivals",
	1,
	undefined,
	async (pool, worker, submit, root) => {
		const ran = [];
		const busy = submit(call(next));
		expect(worker.calls.size).toBe(1);
		const reply = await worker.thread.take();
		const first = await submit(() => ran.push(1));
		const second = await submit(() => ran.push(2));
		const third = submit(() => ran.push(3));
		faCancel(first);
		faCancel(second);
		expect(pool.queue).toHaveLength(0);
		const fourth = workers.faPoolSubmit(new FaTask(root), pool, () => ran.push(4));
		await turn();
		expect(pool.queue).toHaveLength(2);
		worker.thread.receive(reply);
		await turn();
		expect(ran).toEqual([3, 4]);
		expect((await busy).value).toBe(1);
		expect((await third).value).toBe(1);
		expect((await fourth).value).toBe(2);
		workers.faPoolShutdown(pool);
		expect(worker.dead).toBe(true);
	},
	2,
);
