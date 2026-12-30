# Threads and shared values

How several tasks, and later several threads, use the same value. [The documentation](../documentation/advanced/concurrency.md) gives the rules of the language. The lead decided this design on 30 December 2026. The [conformance programs](../conformance/level-7/concurrency/) show each rule on every engine.

The work has three parts: the shared values between the tasks of one thread, which are done, then `for parallel`, then the workers.

## One type of the compiler, the rest in Fa

The compiler only knows one new type, the **cell**: a counted handle on contents. `Mutex`, `Channel` and the atomics are [types of the library](../packages/std/library/concurrency/), written in Fa over it:

```fa
export type = @Cell {
	value: Integer = 0

	function add = (self, amount: Integer): Integer => {
		mutable use state = @contents(self)
		state.value += amount
		state.value
	}
}
```

- `@Cell { … }` declares the type of the handles. A literal of this type creates the contents and their first handle.
- `@contents(handle)` opens the contents under a name, which is an ordinary reference.
- `@taskTicket()`, `await @taskPark(ticket)` and `@taskWake(ticket)` let a task wait until another one wakes it.

Only the library can write these names (`META012`).

A copy of a handle is another handle, so the checker treats it as a number: it has no place inside, a call loads it, and nothing links two handles of the same contents. This is why the methods declare no effect, and why a function type without effects accepts them.

`mutable use` counts as a change outside, so a `derived` value or a component property can read a shared value and can't change it (`REA002`, `CMP003`).

The checker doesn't follow what the other handles do while a method has the contents open. So the library carries the proof, as `unsafe` code would in Rust, with one rule: **a method doesn't use an opened name after it calls another method of the same value or waits**. `Mutex.lock` breaks this rule on purpose: the function receives the contents and can wait, because its permit keeps every other task out. A program can't write `@contents`, so it can't make this mistake.

A cell can't hold a unique value (`CONC021`). Its contents end with the last handle, and JavaScript never knows when this happens.

## Waiting with a ticket

A ticket is the number of one wait of one task. `@taskPark(ticket)` waits, and `@taskWake(ticket)` makes this task ready. A ticket whose task was cancelled, or already woken, does nothing. An engine keeps one map, from the tickets to the tasks that wait.

A [`Semaphore`](../packages/std/library/concurrency/Semaphore.fa) holds a number of permits and the tickets of those who wait for one, in order. A permit that comes back goes to the first of them without becoming free in between, so nobody can take its turn. This task is then **called**: it has its permit, and has not run yet.

A cancellation can arrive while a task waits, or once it is called. Both cases are one destructor. A [`Permit`](../packages/std/library/concurrency/Permit.foreign.fa) exists before the wait. When it ends, a ticket that is still in the queue leaves it, and any other one gives its permit to the next task.

A `Mutex` is a value and a semaphore of one permit.

A `Channel` keeps the order of the calls, although a called task takes its value later:

- **To receive**, a semaphore counts the values, and each permit is spent by the exchange. The first values of the queue belong to the called tasks, so a call that doesn't wait takes the value after theirs.
- **To send** into a full channel, a task puts its value in the queue at once, beyond the capacity, and waits with a ticket. A receiver can't have this value yet. When a place becomes free, the first of these values is counted, and its task is woken. So a later `trySend` can't go before it. If the task is cancelled while it waits, a [destructor](../packages/std/library/concurrency/Sending.foreign.fa) takes the value back. After that, the value is sent.
- **`close()`** removes the values that have no place, and wakes their tasks, which find their ticket still there and fail. The tasks that wait for a value end when the queue is empty, which the last called task can decide later than `close()`.

A blocking call can't wait for a ticket in a page or on Bun, whose only thread it would keep (`CONC020`).

## A lock takes a function

`lock` calls a function with the value, instead of giving a guard to keep. The function is an ordinary callback with a declared effect, `mutates guard.value`, so the existing rules forbid everything that a guard would need new rules for: keeping it, giving it to a task, or using the value after the end of the lock. What the function returns is the result of the lock, and its errors go through.

A guard object was the documented form until then. It needed a reference inside an object that moves, which no other type of the language has.

## In each engine

| | A cell | Its contents |
| --- | --- | --- |
| Interpreter | a counted reference | a value |
| JavaScript | an object with one field, `contents` | the value of this field |
| Native | a pointer to a block with a count, made like the [environment of a closure](native-code.md#closures) | the bytes after the header |

The methods are ordinary functions, so an increment is a load, an addition and a store, which LLVM inlines.

A cycle of handles is never freed on native. The language has no other cycle, and a collector for this one case would cost more than it gives.

## With several threads

These points are decided and not written yet:

- The count of a cell becomes atomic, and each method runs alone between two of its waits. The rule of the library above is exactly what this needs, so the Fa code stays the same.
- A woken task belongs to its thread, so a ticket names the thread too.
- In JavaScript, a shared value can't cross to a worker, which is a compile error. The memory that two JavaScript threads can share holds only bytes, so a shared mutex would need a second representation of every type.

## Rejected

- **Functions of the platform for each type.** The interpreter can't run them, and the order of the waits would be decided three times.
- **An `ordering` on each operation of an atomic.** It was documented. A wrong one is a bug that no test shows on x86, and the gain only exists in code that this library can write itself. Every operation is sequential.
- **A value moved into a channel when it isn't used afterwards.** `send` copies it, because a parameter always borrows. [A general rule for the last use of an argument](tasks/Take%20an%20argument%20at%20its%20last%20use.md) would serve every function that stores what it receives.
