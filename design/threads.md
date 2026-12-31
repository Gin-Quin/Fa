# Threads and shared values

How several tasks and several threads use the same value. [The documentation](../documentation/advanced/concurrency.md) gives the rules of the language. The lead decided this design on 30 December 2026. The conformance programs show each rule: the [shared values](../conformance/level-7/concurrency/) on every engine, and the [parallel loops](../conformance/level-7/parallel/) on native.

The work had three parts, all done: the shared values between tasks, `for parallel`, then the [workers](#workers). The [task](tasks/Run%20code%20on%20several%20threads.md#workers) holds the design agreed for the workers and what remains.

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

`for parallel` gives the rounds of a loop to several threads and goes on when all of them have ended. It exists on native only (`CONC010` elsewhere): the threads of JavaScript share nothing but bytes.

**The compiler proves that the rounds are apart.** Two of them never touch the same place if one of them changes it, unless it is a shared value. The [loans pass](lowering.md#rounds-of-a-parallel-loop) shows it on the final code of the program, functions included, and refuses what it can't show (`CONC023`). The functions of C are outside this proof. So the generated code needs no lock for ordinary values, and no annotation tells which types can cross a thread.

**What belongs to a thread stays there.** A task, an observer and a `state` value belong to the thread that made them. A round starts no task, declares no observer and changes no value that an observer can follow (`CONC022`, `CONC023`). It can't touch a task made outside either, not even to cancel it. It never suspends itself, so `await` is refused. A blocking call can wait for another round. A thread runs its group in order, so only a loop with as many threads as rounds promises that each round starts.

**An error is the one of the first round that fails**, in the order of the loop. All the rounds before it run, so the result doesn't depend on the threads. The rounds after it that have not started never do.

The [native code](native-code.md#rounds-on-several-threads) and its runtime decide the number of threads and the size of the groups. The rounds of a loop inside an observer all run on its thread, since the observer depends on what this thread reads. While several threads run, nothing observes: a source that a round lends is empty, and no thread touches the graph.

The interpreter runs the rounds in order, which is one of the orders allowed. It can't run rounds that wait for one another, so [such programs](../conformance/level-7/parallel/waiting-rounds.fa) announce `-- needs: threads`.

### Functions of the library

[`std.parallel`](../packages/std/library/parallel/) holds `map`, `filter`, `reduce`, `some` and `every`. They are functions of an array, written over one of them, [`inParts`](../packages/std/library/parallel/inParts.fa): it cuts the array into at most 64 parts, gives them to a `for parallel` and joins the results in order.

A parameter that is a function can come from anywhere. The function that runs it in rounds records this in its summary, and each caller answers for the function that it gives: this one must change nothing and can't belong to a thread. So the rule of the loop holds through any number of functions, and the signature says nothing more than an ordinary one.

## With several threads

- **Each cell has a lock** once the program has a parallel loop or a worker, except the cells of the workers. A function of the library that opens the contents of a parameter holds the lock from its start to its end. The rule of the library above is exactly what this needs: a method never waits nor calls another one with the contents open. `Mutex.lock` waits, so it is left out, and its permit protects the contents. The same thread can take a lock twice.
- **What another thread must not see half done** is one method: a [semaphore](../packages/std/library/concurrency/Semaphore.fa) takes a permit or a place in its queue at once, and a [channel](../packages/std/library/concurrency/Channel.fa) does the same with a value. A called task finds its value by its position among the called ones, because they can run in another order on several threads.
- **A ticket is unique in the program.** A blocking call that can't suspend a task keeps its thread until the ticket is woken, whichever thread does it. A ticket woken before its wait doesn't wait. In a loop, a ticket that belongs to a task of the first thread is kept, and the task is ready after the loop. Between workers, it holds the number of its lane, which receives a message.
- **When every thread waits, the program stops**, with the message of a blocking call whose task can't run. The runtime keeps one count of the threads that can go on, for those of the loops and of the workers.
- **Each thread knows whether it runs a round.** A loop inside a round then stays on its thread, even when the loop outside has a single round or thread. Other threads can run for the workers, so their presence says nothing about a loop.

## Workers

A worker is an ordinary type whose value lives apart: only its actions open it, one at a time. The [task](tasks/Run%20code%20on%20several%20threads.md#workers) holds the design agreed on 30 December 2026, and the [conformance programs](../conformance/level-7/workers/) show each rule.

### A cell with a name, and an action

`type Stock = Worker { … }` declares a cell, as `@Cell` does, whose type also carries the name of its declaration. Two workers with the same fields stay two types, and every engine knows which cells have a queue.

The checker writes one function for each [call through a handle](../packages/checker/src/tasks/actions.rs): `%start(handle, arguments…)` opens the contents and calls the method. The IR gives this function to the worker with `act %start(copy(stock), 2)`, which gives an ordinary task. So `await`, `Task.all` and the errors need nothing new. Inside the worker, `self` is the plain contents, and `self.f()` is a plain call.

The caller computes the omitted defaults, as for any `start`. A default that uses `self` or computes from another parameter is refused in the call: the function that computes it receives all the parameters before it, and the caller doesn't have the contents.

**An action owns what it receives**, like a [detached task](decisions.md#a-detached-task-owns-values). The rules that refuse a borrowed argument already existed. The types that can't cross are those whose value depends on the thread or the code that made it (`CONC024`). The contents of a worker can't cross either, at any depth: outside, they would be an ordinary value with the private fields and the methods of the worker.

**What an action uses** is found on the graph of the calls, which also holds the functions given as values. Every public method of a worker is checked, even one that nothing calls, so an error stands beside the method and not at a distant call.

- `CONC025` refuses a module value that can change, and one that can't cross.
- `CONC026` refuses a cycle of types whose actions wait for each other. An action that nobody waits for makes no link, and neither does a lock or a channel. A cycle is safe when each of its waits leads to an older worker, since no worker is older than itself. Such a wait calls a worker that comes from [a field of the contents](../packages/checker/src/tasks/actions.rs) which nothing in the program changes: the worker was there before the one that waits. So a chain or a tree of nodes is accepted, and one wait of another kind is enough to refuse the cycle.

This proof needs two facts about the fields. The checker notes every change of a field of a worker, where it already follows the changes for the [signatures](checker.md). And only the literal of a worker creates its contents: neither `{ … }` nor a record with the same fields converts to them, or an action could make contents that hold a newer worker. `readonly` proves nothing here, since a method of the type can still change such a field.

### The queue

- An action takes its place in the queue when it is sent, and keeps the worker until it ends. The next one becomes ready then.
- Before its first turn, a cancellation removes the action and drops its arguments. Afterwards the task that waits ends as cancelled, and the action goes on. Its outcome is dropped at its end.
- The entry waits for the accepted actions, as for the detached tasks.
- A worker ends with its last handle, and each action holds one. Its contents own nothing that needs a destructor (`CONC021`), so any thread can release them.
- The queue has no limit, and an action has no time limit. Both would add errors to every call. A program that needs them has channels and `Task.any`.

### Threads of a native program

A [lane](../packages/native-runtime/src/workers.rs) is a thread with a scheduler of its own. The first one is the thread of the program. The runtime opens the others one at a time, up to the number of cores, when an action finds no free lane.

**A worker stays on a lane as long as it has actions**, then can go to any other one. A lane that is free takes it, else the one with the fewest actions. So a worker is never read by two threads, and its contents need no lock. An atomic number holds the lane and the count of actions, and a sender changes both at once.

**The lanes only share messages**: an action, its outcome, a cancellation, a woken ticket, and a change of what a worker shows. A task never leaves its lane. On the side of the caller, another task stands for the action and ends when the outcome arrives.

- A lane without work sleeps on a file of the system, which also ends its wait for a time or a socket.
- When every lane sleeps without a time or a socket, nothing can wake one: the program stops with the message of a blocking call that can't end.
- **A blocking call keeps its [stack](../packages/native-runtime/src/stacks.rs)**, and its lane goes on with the messages and the other workers on another one. So the calls that wait on a lane end in any order. A blocking `sleep` stops the lane.
- Only the worker of the call stays as it is. Its pending blocks and the cancellations of its tasks wait for the end of the call. Those of the other workers run after each turn.
- A new stack has the size of the first one, and takes memory only for the pages that it reaches. All of them take at most half of the addresses that the system allows, which is about 1,700 calls at once with 30 GB of memory. Without room for one more, the turns go on above the call, which then also waits for the calls that they make.
- Once a lane is open, the counts of references are atomic.
- **A `for parallel` opens its own threads**, on any lane. They are not lanes: they only take rounds, and a call that waits there keeps its thread. The lane of the loop takes rounds too. When one of them waits, or while the last threads end, the lane goes on with its messages and its other workers, because a round can wait for one of these.

### What a worker shows

A public `state` field can be read from outside when its value is compared as a whole: a number, a text, a choice between them. Nothing inside such a value needs a notification of its own. The read is `worker.read(stock, "available")` in the IR.

**The end of an action publishes the fields together**, and tells which ones differ. The runtime keeps the published values apart from the contents, since a waiting action can have changed these.

- **On native**, they stand in a [block that nothing changes](../packages/native-runtime/src/shown.rs). A lane whose observers read a worker has a mirror: a share of this block and a source for its graph. The end of an action sends one message to each lane with a mirror, unless one is already on its way. The lane then takes the last values, so it can skip some. This message leaves before the outcome of the action, which gives the promise about `await`.
- **A mirror doesn't hold the worker.** It ends with the message that finds no observer, or when the worker ends.
- **The pending blocks run after the messages**, before the task that they made ready.
- **In JavaScript**, each lane that holds a handle receives the changes, and its object for the worker has one source for each field that is read.
- **On the interpreter**, one thread means one copy of the values and one source.

A worker can't keep a subscription, so an observer inside an action ends with it. The feedback of two observers through actions crosses turns, and the [limit of the pending blocks](intermediate-representation.md#observers) doesn't see it.

### Threads in JavaScript

A lane is a `Worker` of the host, in a page and on Bun. It runs the whole script again, and only its actions. The [output](javascript-output.md#312-workers) describes the runtime. It differs from the native one where the host does:

- **Nothing is shared**, so a cell can't cross (`CONC024`). A shared mutex would need a second representation of every type, over bytes.
- **The program passes on every message.** Two lanes never speak to each other. So one place knows the order of everything, the lane of each worker and who holds its handles. The price is a second copy between two workers, and a wait while the program computes.
- **A worker keeps its lane.** Moving it would copy its contents. The program gives a new worker to the lane that has the fewest actions, then the fewest workers. So workers that rest take no place. Two workers of one lane can still compute at the same moment, and then one waits for the other.
- **The messages of a turn leave at its end.** An action that its own turn cancels never begins, whatever the speed of the machine.
- **A handle is a number**, with what the worker shows. Each lane has at most one object for it. When the collector takes this object, the lane tells the program, which forgets a worker without a handle nor an action. The collector gives no moment for this, and no program can see it.

The program ends its lanes with it. A stop in a lane ends everything. When all of them wait for a ticket, the program stops with the usual message.

The interpreter has one thread, with a queue for each worker.

## Rejected

- **A file suffix for the workers**, `.worker.fa`. It was documented. `Worker { … }` says it where the type is declared, and the file follows the ordinary rules.
- **A pool of workers.** It was documented, with a copy of the state in each worker, a restart and a time limit. Ten calls to one `Stock` must never create ten inventories, and a restart contradicts an action that ends what it started. An array of workers says the same without a type.
- **A limit on the queue of a worker.** Each action would then wait for a place or fail with an error of its own, even for the callers that already await their actions. A [`Semaphore`](../documentation/advanced/concurrency.md#limiting-the-calls) gives the limit to the callers that need one, on every engine.
- **`stop()` on every worker.** It would add an error to each call of every handle. The actions already end by themselves, and a worker that must close says so with its own errors.
- **A handle that has one owner.** It was documented. Then two objects can't use the same worker, which is what a worker is for.
- **A lock instead of a queue**, with the action on the thread of its caller. An action that waits would keep a lock across turns, and its task would have to change thread.
- **A read that waits for the present value.** Each read of a field would be an `await`, which a `derived` value can't have. An action that gives the value already exists for this.
- **A channel between each pair of lanes in JavaScript.** It saves a copy between two workers. The program would then have to ask every lane whether a handle is still on its way, and when all of them wait.
- **Functions of the platform for each type.** The interpreter can't run them, and the order of the waits would be decided three times.
- **An `ordering` on each operation of an atomic.** It was documented. A wrong one is a bug that no test shows on x86, and the gain only exists in code that this library can write itself. Every operation is sequential.
- **A view, as in `items.parallel().map(f)`.** It was documented. The view would be a type with a copy of the methods of an array, and with an order of calls that the others don't have. `map(items, f)` of `std.parallel` is one function, whose name says what is special about it.
- **A `for` that becomes parallel by itself.** Its cost depends on what a round does, which the compiler can't know, and its output would come in another order.
- **An error that lists those of all the rounds.** A program would have to handle a second type of error for each loop, and the list would depend on the threads.
- **A value moved into a channel when it isn't used afterwards.** `send` copies it, because a parameter always borrows. [A general rule for the last use of an argument](tasks/Take%20an%20argument%20at%20its%20last%20use.md) would serve every function that stores what it receives.
