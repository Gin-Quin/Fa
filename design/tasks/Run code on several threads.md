---
status: todo
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-7, workers, concurrency, reactivity]
ids: []
depends-on: ["[[Store objects in pools]]"]
---

# Run code on several threads

The [thread design](../threads.md) covers the three parts, written on 30 December 2026. The third one was reviewed on 31 December 2026, and the [owner answered](#answers-of-the-owner) its open questions.

1. [Shared values](../../documentation/advanced/concurrency.md#shared-values) between the tasks of one thread on every engine (`Mutex`, `Channel` and the atomics).
2. [Parallel loops and functions](../../documentation/advanced/concurrency.md#1-parallel-iterations) on native (`for parallel` and `std.parallel`).
3. [Workers](../../documentation/advanced/concurrency.md#2-workers) on every engine: actions, lifetime, then observation. Native and JavaScript run them on several threads, and the interpreter in turns on one.

## Workers

Design agreed on 30 December 2026. The [documentation](../../documentation/advanced/concurrency.md#2-workers) and the [notes](../threads.md#workers) describe what was delivered. [Below](#what-the-implementation-decided) are the answers to the questions that this design left open.

A worker owns its state and runs one action at a time. Declare it in an ordinary file. The `Worker` declaration replaces the special file suffix `.worker.fa`.

```fa
-- Stock.fa
export type = Worker {
	available: Integer

	function reserve = (self): Boolean mutates self => {
		if self.available == 0 { return false }
		self.available -= 1
		true
	}
}
```

```fa
use Stock = folder.Stock

let stock = Stock { available = 1 }
let first = start stock.reserve()
let second = start stock.reserve()
console.log(await second) -- false
console.log(await first)  -- true
```

- A public instance method is an action. Fields can be supplied at construction. Only the worker can change them. Keep `#` for private members and `self.f()` for a local call. Check `mutates self` inside the worker. Sending a message leaves the handle unchanged, so `let` suffices and several calls can be pending. Two tasks mutating an ordinary object still fail with `REF013`.
- Use the [ordinary async calls](../../documentation/advanced/concurrency.md#calling-async-functions). `start` submits the call and gives a local `Task` with the action's result and errors. `await` waits for it. A blocking call is native only. Preserve submission order per sender. Different senders can arrive in either order. The current action keeps its turn across every `await`.
- Cancellation removes a queued call and destroys its arguments. Once the action starts, cancellation ends the caller's wait and discards the reply. The action finishes before the next one starts. Neither cancellation nor failure rolls back changes or restores transferred arguments.

### What crosses the boundary

Apply the storage rules to initial fields, arguments, results and errors, including nested values and captures. Copy ordinary values, move a collection at its last use or require `copy` to keep it. A transfer invalidates the source at submission. Reject borrowed references, tasks and access to mutable module state through helpers. Requirements stay local.

`Stock` itself is shareable. Two calls to `Shop { stock }` give both shops access to the same worker through messages on every target. A copy keeps that identity. There is no separate address type or universal `stop()`. A worker that needs to close for business can define an action with its own errors. Shared memory (`Mutex`, `Channel` and atomics) can cross between workers on native only.

### Scheduling and lifetime

**Let the runtime schedule workers by default.** Each construction creates independent state and a queue. Many workers can use a bounded set of execution threads. A suspended action keeps its worker's turn while another worker can use the thread. Check progress when a native blocking call needs a worker on the same saturated pool.

Try the first version without a public `WorkerPool`. Scheduling ten calls to one `Stock` must never create ten inventories. A separate library abstraction would make sense for dispatching jobs to interchangeable instances with independent state. Decide how to bound pending work and handle timeouts. The documented restart from a copy of the initial state conflicts with letting a started action finish.

The [caller's result slot](../native-code.md#4-functions) can hold a handle. The worker lives while a handle or accepted work keeps it alive. Reuse [native reference counting](../native-code.md#shared-values), count pending and running actions, and arrange final cleanup in the worker's own context. Decide how JavaScript releases resources without relying on prompt garbage collection. Account for cycles of strong handles separately from cycles of waits.

### Observing a worker

In the example, change the field to `state available: Integer`. Let callers write `watch { console.log(stock.available) }` or `derived soldOut = stock.available == 0`. Public `state` fields expose a read-only local snapshot. Ordinary fields stay private after construction. Keep [reactive dependencies](../../documentation/advanced/reactivity.md#reactivity-and-concurrency) local to each observer.

- Carry the initial snapshot with the handle. Start with fields that Fa can copy implicitly and compare. Publish the changed fields together at action completion, even on error. Use messages for progress during a long action.
- Apply snapshots in version order at local scheduling points. Intermediate versions may be skipped. Before a direct `await stock.reserve()` resumes, apply at least the version of its reply. Decide what to guarantee after `await shop.buy()` when the shop called the stock. A snapshot can be stale, so the action must check availability itself.
- A worker runs a pending `watch` between actions, never in the middle of a suspended action. Remove subscriptions when observation ends. Notification links alone must not keep workers alive. Address feedback loops between observers.

## What the implementation decided

| Question | Answer |
| --- | --- |
| Pending work and timeouts | The queue has no limit and an action has no time limit. A caller awaits, takes a permit of a `Semaphore` before each action, or stops waiting with `Task.any`. |
| A blocking call on a saturated thread | The call keeps its stack, and the thread goes on with its messages and the other workers on another one. When every thread waits, the program stops with an error. |
| The end of a worker | Its last handle and its last action. The contents never need a destructor, so the thread that drops the last handle releases them, and the collector does it in JavaScript. |
| Cycles of handles | Never freed on native, as for the [other shared values](../threads.md#in-each-engine). |
| Cycles of waits | Refused by type (`CONC026`), through indirect calls too, unless each wait leads to an [older worker](../threads.md#a-cell-with-a-name-and-an-action). |
| Fields that can be observed | Public `state` fields with a number, a text, a Boolean, a member of an enumeration or a choice between them. Any other type is `CONC024` at the read. |
| After `await shop.buy()` when the shop called the stock | Nothing is promised about the stock. |
| Observers inside a worker | They end with the action that declared them. A worker can't keep a subscription, so nothing runs between two actions. |
| Feedback between observers and actions | Not detected: it crosses turns. The documentation says so. |
| Requirements of an action | Refused where they are declared (`CONC024`). An action can `provide` one inside. |

### Answers of the owner

The owner had no objection to the first three choices, and answered the last two on 31 December 2026.

1. **A shared value can't go to a worker in JavaScript** (`CONC024`), whose threads share no memory.
2. **The program waits for every accepted action** before it ends, even when no handle is left.
3. **Only simple `state` fields can be observed.** A record or an array needs an action that gives it.
4. **A worker can wait for one of its own type**, when it holds it since its creation in a field that nothing changes. The first version refused it.
5. **No limit on the queue** for now, and no time limit. `Semaphore` is documented as a public type, to [limit the calls](../../documentation/advanced/concurrency.md#limiting-the-calls).

### What remains

- **`Task.all(self.children.map((child) => start child.sum()))`** is refused in a tree, because the lambda receives the worker as a parameter. A list built with `for` is accepted. The check could follow the callback of `map`.
- **In JavaScript**, bytes that move to a worker are copied. [`postMessage` can transfer them](https://developer.mozilla.org/docs/Web/API/Web_Workers_API/Transferable_objects), once the generator knows that nobody else holds their buffer.
- **In JavaScript**, a worker keeps its thread. Two workers placed on the same one can compute at the same moment while another thread is free. Moving a worker that rests would copy its contents.
- **On native**, a blocking `sleep` delays the other workers of its thread.
- **On native**, an action of a resting worker goes to a free thread, which has to wake first. A chain of 5,000 workers that wait for each other takes 0.11 s on one core, against 2.2 to 4.8 s on eight cores of a loaded machine. The thread that sends the action could run it when it has nothing else to do.
- **On native, with a single core**, 50,000 blocking calls to a worker take 6 s, against 0.06 s on two cores. A thread [looks for a message 1,000 times](../../packages/native-runtime/src/locks.rs) before it sleeps, which helps nobody when the other one needs the same core.
- **An omitted argument** whose default uses `self` or computes from another parameter is refused in the call of an action. The worker could compute it at its turn.
- **On native**, thousands of blocking calls that wait at once can stop a correct program under a small limit of addresses (`ulimit -v`): 600 of them do with 4 GB.

## Checks before closing

Done in the [conformance programs](../../conformance/level-7/workers/), unless noted.

- Exercise the example above and two independent shops competing for one item. Exactly one call succeeds. Test a suspended action, both cancellation cases and a worker returned inside a value after its creator exits.
- Reject cycles of possible waits between worker types, including indirect calls and blocking waits. A [wait for an older worker](../../conformance/level-7/workers/older-workers.fa) is accepted, and [putting a newer one in its place](../../conformance/level-7/workers/waits-errors.fa) refuses the cycle. The check can still reject waits that never meet, and cannot rule out deadlocks through locks or channels.
- Check [`Channel.receive`](../../packages/std/library/concurrency/Channel.fa) before allowing cancellation from another thread. It counts receivers already called before acquiring a permit. Cancellation between the two operations could change the position of the next item. Corrected: the semaphore now does both in one operation.
- Give each round of a `for parallel` its thread once a worker has run, so that rounds can wait for each other [after an action](../../conformance/level-7/parallel/waiting-rounds-after-an-action.fa) and [inside one](../../conformance/level-7/workers/rounds-in-actions.fa). Corrected: every loop then ran on a single thread. A loop inside a round [keeps the thread of this round](../../conformance/level-7/parallel/nested-waits-after-an-action.fa).
- Review the workers by two agents that didn't write them. Corrected: [blocking calls of one thread](../../conformance/level-7/workers/blocked-workers.fa) had to end in the opposite order, and [kept the blocks of the other workers](../../conformance/level-7/workers/blocked-observers.fa). [The fields after the 64th](../../conformance/level-7/workers/many-fields.fa) were not observed. A [nested loop](../../conformance/level-7/parallel/nested-waits-in-one-round.fa) took threads when the outer one had a single round. A [computed default](../../conformance/level-7/workers/defaults.fa) stopped the compiler. The [contents of a worker](../../conformance/level-7/workers/boundary-errors.fa) could leave it inside another value. On Bun, a program could [end with status 1](../../conformance/level-7/workers/given-only.fa) after its success.
- Test initial observation, stale replies, failure after a mutation, and dropping the last observer. Stress creation and release with many more workers than threads. Compare the interpreter, native and JavaScript for the portable cases, then complete the [level review](Implement%20language%20level%207.md) (to do).
