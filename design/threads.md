# Threads and shared values

How several tasks and several threads use the same value. [The documentation](../documentation/advanced/concurrency.md) gives the rules of the language. The lead decided this design on 30 December 2026. The conformance programs show each rule: the [shared values](../conformance/level-7/concurrency/) on every engine, and the [parallel loops](../conformance/level-7/parallel/) on native.

The work has three parts: the shared values between the tasks of one thread, then `for parallel`, which are done, then the workers.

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

## The rounds of a loop

`for parallel` gives the rounds of a loop to several threads and goes on when all of them have ended. It is the only statement that starts threads today, and it exists on native only (`CONC010` elsewhere): the threads of JavaScript share nothing but bytes.

**The compiler proves that the rounds are apart.** Two of them never touch the same place if one of them changes it, unless it is a shared value. The [loans pass](lowering.md#rounds-of-a-parallel-loop) shows it on the final code of the program, functions included, and refuses what it can't show (`CONC023`). The functions of C are outside this proof. So the generated code needs no lock for ordinary values, and no annotation tells which types can cross a thread.

**What belongs to a thread stays there.** A task, an observer and a `state` value belong to the thread that made them. A round starts no task, declares no observer and changes no value that an observer can follow (`CONC022`, `CONC023`). It can't touch a task made outside either, not even to cancel it. It never suspends itself, so `await` is refused. A blocking call can wait for another round. A thread runs its group in order, so only a loop with as many threads as rounds promises that each round starts.

**An error is the one of the first round that fails**, in the order of the loop. All the rounds before it run, so the result doesn't depend on the threads. The rounds after it that have not started never do.

The [native code](native-code.md#rounds-on-several-threads) and its runtime decide the number of threads and the size of the groups. The rounds of a loop inside an observer all run on its thread, since the observer depends on what this thread reads. While several threads run, nothing observes: a source that a round lends is empty, and no thread touches the graph.

The interpreter runs the rounds in order, which is one of the orders allowed. It can't run rounds that wait for one another, so [such programs](../conformance/level-7/parallel/waiting-rounds.fa) announce `-- needs: threads`.

### Functions of the library

[`std.parallel`](../packages/std/library/parallel/) holds `map`, `filter`, `reduce`, `some` and `every`. They are functions of an array, written over one of them, [`inParts`](../packages/std/library/parallel/inParts.fa): it cuts the array into at most 64 parts, gives them to a `for parallel` and joins the results in order.

A parameter that is a function can come from anywhere. The function that runs it in rounds records this in its summary, and each caller answers for the function that it gives: this one must change nothing and can't belong to a thread. So the rule of the loop holds through any number of functions, and the signature says nothing more than an ordinary one.

## With several threads

- **Each cell has a lock** once the program has a parallel loop. A function of the library that opens the contents of a parameter holds the lock from its start to its end. The rule of the library above is exactly what this needs: a method never waits nor calls another one with the contents open. `Mutex.lock` waits, so it is left out, and its permit protects the contents. The same thread can take a lock twice.
- **What another thread must not see half done** is one method: a [semaphore](../packages/std/library/concurrency/Semaphore.fa) takes a permit or a place in its queue at once, and a [channel](../packages/std/library/concurrency/Channel.fa) does the same with a value. A called task finds its value by its position among the called ones, because they can run in another order on several threads.
- **A ticket is unique in the program.** A blocking call that can't suspend a task keeps its thread until the ticket is woken, whichever thread does it. A ticket woken before its wait doesn't wait. A ticket that belongs to a task of the first thread is kept, and the task is ready after the loop.
- **When every thread waits, the program stops**, with the message of a blocking call whose task can't run.

Still decided and not written, for the workers: in JavaScript, a shared value can't cross to a worker, which is a compile error. The memory that two JavaScript threads can share holds only bytes, so a shared mutex would need a second representation of every type.

## Rejected

- **Functions of the platform for each type.** The interpreter can't run them, and the order of the waits would be decided three times.
- **An `ordering` on each operation of an atomic.** It was documented. A wrong one is a bug that no test shows on x86, and the gain only exists in code that this library can write itself. Every operation is sequential.
- **A view, as in `items.parallel().map(f)`.** It was documented. The view would be a type with a copy of the methods of an array, and with an order of calls that the others don't have. `map(items, f)` of `std.parallel` is one function, whose name says what is special about it.
- **A `for` that becomes parallel by itself.** Its cost depends on what a round does, which the compiler can't know, and its output would come in another order.
- **An error that lists those of all the rounds.** A program would have to handle a second type of error for each loop, and the list would depend on the threads.
- **A value moved into a channel when it isn't used afterwards.** `send` copies it, because a parameter always borrows. [A general rule for the last use of an argument](tasks/Take%20an%20argument%20at%20its%20last%20use.md) would serve every function that stores what it receives.
