// Run directly with Node as well as in the Bun runtime suite.
import assert from "node:assert/strict";
import { test } from "node:test";

import { FaHashMap, FaPool, FaSet, FaValuePool } from "./collections.js";
import { FaAtomic, FaChannel, FaMutex, faSharedHandle } from "./concurrency.js";
import { faFormat } from "./format.js";
import { faRevive, faShare } from "./workers.js";

/** @param {any} value */
function roundTrip(value) {
	return faRevive(structuredClone(faShare(value)));
}

for (const depth of [31, 32, 33, 34, 20000]) {
	test(`worker arguments and results at depth ${depth}`, () => {
		const counter = new FaAtomic(1);
		/** @type {any} */
		let root = { counter };
		for (let index = 0; index < depth; index++) root = { next: root };
		const [argument] = roundTrip([root]);
		let result = roundTrip(argument);
		for (let index = 0; index < depth; index++) result = result.next;
		result.counter.increment();
		assert.equal(counter.load(), 2);
	});
}

test("worker metadata cannot collide with record fields", () => {
	const record = JSON.parse('{"$faShared":"channel","receivers":"mine","$t":"tag","$v":1}');
	const other = roundTrip({ record, channel: new FaChannel(1) });
	assert.ok(other.channel instanceof FaChannel);
	assert.deepEqual(other.record, record);
});

test("records cannot select a worker kind or invoke share", () => {
	const record = {
		$faShared: "fa:Set",
		items: [1],
		constructor: "Map",
		[Symbol.toStringTag]: "fa:Pool",
		[faSharedHandle]: true,
	};
	Object.defineProperty(record, "share", { value: () => assert.fail("called share") });
	assert.deepEqual(roundTrip(record), { $faShared: "fa:Set", items: [1], constructor: "Map" });
});

test("only own enumerable fields travel and functions still fail to clone", () => {
	const record = JSON.parse('{"__proto__":{"$faShared":"mutex"},"share":4}');
	Object.defineProperty(record, "constructor", { get: () => assert.fail("read constructor") });
	assert.deepEqual(roundTrip(record), { ["__proto__"]: { $faShared: "mutex" }, share: 4 });
	assert.throws(() => roundTrip({ share() {} }), { name: "DataCloneError" });
});

test("repeated sends snapshot nested collections and bytes but share atomic effects", () => {
	const counter = new FaAtomic(0);
	const bytes = new Uint8Array([0, 255, 4]).subarray(1);
	const key = { coordinates: [1, 2] };
	const pool = new FaPool([{ counter, bytes }]);
	const map = new FaHashMap([[key, new Map([["pool", pool]])]]);
	/** @type {any} */
	let root = { map, counter, set: new FaSet([key]), values: new FaValuePool([1, 2]) };
	for (let index = 0; index < 64; index++) root = [root];
	const first = roundTrip(root);
	bytes[0] = 9;
	const second = roundTrip(root);
	for (const [sent, expected] of [
		[first, 255],
		[second, 9],
	]) {
		let message = sent;
		for (let index = 0; index < 64; index++) message = message[0];
		const lookup = { coordinates: [1, 2] };
		assert.ok(message.set.has(lookup));
		assert.deepEqual([...message.values], [1, 2]);
		const received = message.map.get(lookup).get("pool");
		assert.ok(received instanceof FaPool);
		const [item] = received;
		assert.deepEqual(item.bytes, new Uint8Array([expected, 4]));
		item.bytes[1] = 5;
		assert.equal(item.counter, message.counter);
		item.counter.increment();
		assert.equal(message.counter.load(), counter.load());
	}
	assert.equal(counter.load(), 2);
	assert.deepEqual(bytes, new Uint8Array([9, 4]));
	assert.equal(map.get(key)?.get("pool"), pool);
});

test("a handle transmits shared views without copying local waiters", () => {
	const mutex = new FaMutex(7);
	const channel = new FaChannel(2);
	const first = roundTrip({ mutex, channel });
	mutex.waiters.push({ resolve() {} });
	const second = roundTrip({ mutex, channel });
	assert.equal(mutex.waiters.length, 1);
	assert.deepEqual(second.mutex.waiters, []);
	assert.notEqual(first.mutex.waiters, second.mutex.waiters);
	assert.notEqual(first.channel.receivers, second.channel.receivers);
	assert.notEqual(first.channel.senders, second.channel.senders);
	assert.equal(first.channel.trySend(3), true);
	assert.equal(second.channel.tryReceive(), 3);
});

test("shared handle configuration survives one send and forwarding", () => {
	const ready = new FaAtomic(false);
	const count = new FaAtomic(0);
	const channel = new FaChannel(1);
	const mutex = new FaMutex(2);
	const first = roundTrip({ ready, count, channel, mutex, again: [ready, count, channel, mutex] });
	for (const copy of [first, roundTrip(first)]) {
		assert.equal(faFormat(copy.ready), "<AtomicBoolean>");
		assert.equal(faFormat(copy.count), "<AtomicInteger>");
		assert.equal(copy.channel.capacity, 1);
		assert.equal(copy.mutex.value, undefined);
		assert.equal(copy.again[0], copy.ready);
		assert.equal(copy.again[1], copy.count);
		assert.equal(copy.again[2], copy.channel);
		assert.equal(copy.again[3], copy.mutex);
		copy.ready.store(true);
		copy.count.increment();
	}
	assert.equal(ready.load(), true);
	assert.equal(count.load(), 2);
});
