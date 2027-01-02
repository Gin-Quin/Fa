# Concurrency

Concurrency is a first-class citizen in Fa, designed to help you build high-performance applications that can handle multiple tasks at the same time.

## What is concurrency?

Concurrency is the ability to handle multiple tasks at the same time, though not necessarily simultaneously. It allows your program to make progress on multiple fronts, improving responsiveness and throughput.

Fa gives you three tools, each suited to a different kind of work:

- **async functions**, for work that waits (network, file system, timers),
- **parallel iterations**, for work that computes,
- **workers**, for a state that several tasks use, one call at a time.

Async functions, tasks and cancellation work today, on Bun, in a page and in native executables, with `sleep` of `std.time`, [files](/operations/files) and [HTTP](/operations/http) to wait for. So do [channels](#channels), [mutexes and atomics](#shared-values). [Parallel iterations](#1-parallel-iterations) work in native executables. [Workers](#2-workers) work on every target, on several threads.

Since Fa compiles to native code, WebAssembly and JavaScript, some of these tools are only available on specific targets (see [what each target supports](#what-each-target-supports)).

Tasks started with `start` all run on the thread that started them, one at a time, as in JavaScript: they take turns at each `await`. Threads only come from [workers](#2-workers), and from [parallel iterations](#1-parallel-iterations) in native executables.

## Async programming

One of Fa's most powerful features is its **colorless async** design. Unlike many languages that distinguish between synchronous and asynchronous functions (creating "colored" functions), Fa allows any function defined as `async` to be called both synchronously and asynchronously.

### Why colorless is better

Colored async functions divide code in two: an asynchronous function can only be awaited from another asynchronous function, which forces developers to write two versions of the same function, one synchronous and one asynchronous. This leads to code duplication and increased complexity.

Fa handles this natively: you write an `async` function once, and each caller chooses whether to wait for it or to block.

### Defining async functions

Like in JavaScript and Rust, a function that *can be asynchronous* is defined with the `async` keyword.

**This does not mean that the function is always asynchronous**, as it can be called as a synchronous function. It only means that the function *may* suspend, and can therefore be awaited, or started in the background.

```fa
async function fetchData = (url: String): Response throws HttpError => {
	let response = try await std.http.get(url)
	response
}
```

A function without `async` is always synchronous: when it calls an `async` function without `await`, it blocks. To let a caller suspend instead of blocking, make it `async` too: `async` goes up the call chain as far as you want the code to suspend, and no further.

### Calling async functions

An `async` function can be called in three ways:

1. **Blocking**: the function is called synchronously, blocking the current thread until it completes.
2. **Awaited**: the function is called with the `await` keyword. The current function is suspended until the result is available, and the thread can execute other tasks in the meantime.
3. **Started**: the function is called with the `start` keyword. It runs in the background, and the caller continues with the next statements. `start` returns a [`Task`](#tasks), which can be awaited later.

```fa
async function main = () throws HttpError => {
	-- 1. Blocking (on targets where `std.http.get` can block, see below)
	let data1 = try fetchData("https://api.example.com/data")
	console.log("This is printed once the data is fetched")

	-- 2. Awaited
	let data2 = try await fetchData("https://api.example.com/data")
	console.log("This is printed once the data is fetched, without blocking the thread")

	-- 3. Started
	let task = start fetchData("https://api.example.com/data") -- type: Task<Response> throws HttpError
	console.log("This is printed immediately, before the data is fetched")

	let data3 = try await task
}
```

The return type of a function is always the type of its result (`Response` here). Whether the function is called synchronously or asynchronously is decided by the caller.

The rules:

- `await` is only allowed in an **async context**: the body of an `async function`, an async lambda, a `start do` block, a test, and the top level of a standalone file.
- `await` takes a call of an `async` function, or a `Task` value. Awaiting a call of a function that isn't `async` is an error: call it directly.
- `start` takes any call, `async` or not, or a `do` block. A started task does not run right away: it starts when the current code waits (an `await` whose result isn't ready yet) or returns to the event loop. Other tasks *may* run at any `await`, and *do* run when the code actually waits: an awaited call that finishes without waiting is a plain call.
- A **blocking call** keeps the thread until the function ends. While it runs, every `await` inside it blocks, and every `start` runs its call to the end right away and gives a finished task. The whole thread is blocked, including the other tasks of the thread. A task that was started outside of the call and still runs needs that thread: awaiting it inside the call stops the program.

`start` also accepts a block, to run several statements in the background. A [`start do`](/control-flow/do#start-do) block is an async context, in any function:

```fa
start do {
	let report = await buildReport() catch error => emptyReport
	await sendReport(report) catch error => console.log("The report was not sent: {error.toString()}")
}
```

This task is not kept, so it is [detached](#tasks): it handles its own errors.

### Async function types

`async` is part of a [function type](/functions/defining-functions#function-types):

```fa
type Handler = async (request: Request) => Response

async function handleHome = (request: Request): Response => {
	let page = await loadPage("home") catch error => return Response.notFound()
	Response.html(page)
}

let handler: Handler = handleHome
let response = await handler(request)
```

- A function type without `async` can't hold an `async` function: a call through it would have to block, which the caller didn't ask for.
- A function type with `async` can hold a function without `async`: awaiting it simply calls it.
- A lambda is `async` when its expected function type is: `server.get("/", (request) => await render(request))`.
- Higher-order functions are not async-polymorphic: `items.map(fetchData)` is an error, since `map` takes a function type without `async`. `items.map((item) => fetchData(item))` calls `fetchData` blocking, item by item. To fetch several items at once, start one task per item and combine them with [`Task.all`](#awaiting-several-tasks).

### Blocking calls and targets

At the bottom of the call chain, the platform primitives (network, file system, timers, ...) must provide the version the caller asks for. Some primitives have no synchronous implementation on some targets: network requests on JavaScript, for example, can only be awaited. Calling a function synchronously when its call chain reaches such a primitive is a **compile error** for this target, never a runtime failure:

```
error[CONC020]: This call can wait (`fetchData` → `get` → `fetch`), and a page has no other thread: `await` it, or `start` a task
```

| Primitive | `native` | `wasm` | `web` | `bun`, `node` |
| --- | --- | --- | --- | --- |
| File system, standard input | blocking or async | blocking (through the loader) | not available | blocking or async |
| Network (HTTP client and server, sockets) | blocking or async | async | async | async |
| Timers (`sleep`) | blocking or async | async | async | blocking or async |
| Console output | blocking | blocking | blocking | blocking |
| Waiting for a channel, a mutex or a worker | blocking or async | async | async | async |

The last row means that on JavaScript and WebAssembly, a blocking call can't wait for a channel, a mutex or a worker: only native threads can wait without stopping every other task.

A call of an async function that never waits is accepted. An async function received as a value, such as a callback, counts as one that can wait. A plain function given as an argument counts as called, even when the function that receives it only keeps it: `await` this call instead.

:::note
The compiler can't know what a plain function read from an object, a collection or a variable of a module does. If a blocking call runs such a function, and it starts a task that has to wait, the page stops with a message.
:::

Whether a function can be called blocking on a target is part of its **interface**: the compiler infers it from the function's body, shows it in the function's documentation, and a library that removes it from a function makes a [breaking change](/guides/deploy-a-library#version-it).

## Tasks

`start` evaluates the written arguments and omitted parameter defaults when the task is created, in source order; only its body waits for the task's first turn. An error from an argument or a default is an error of the `start` expression. No task is then created: the values already made for it are destroyed, and a variable written before the error keeps its value, as in any call that fails. Cancelling before the first turn does not undo defaults that already ran.

```fa
async function greet = (name: String = "Ana"): String => name
let task = start greet() -- binds the default now; runs the body on its first turn
console.log(await task)
```

A task has no text: `console.log(task)` is an error (`E-STR-12`), print the result of `await task` instead (see [type conversion](/types/type-conversion#strings)).

An optional call stays optional when started: `start receiver?.method()` gives
`Task<Result>?`, with no task when the receiver is absent. Narrow it or supply a
fallback before awaiting the task. An awaited optional call, `await receiver?.method()`,
gives `Result?`. Both forms skip arguments and defaults when absent.

A `Task` is the handle of a computation started with `start`. Its type declares its result and its errors, like a function type: starting `fetchData` gives a `Task<Response> throws HttpError`. A [fresh](#cancelling-a-task) task also fits a wider type, such as `Task<Response | String>`. Any other task keeps its exact type, and so does an array of tasks.

```fa
async function loadAll = (urls: Array<String>): Array<Response> throws HttpError => {
	mutable tasks: Array<Task<Response> throws HttpError> = []
	for url in urls {
		tasks.push(start fetchData(url))
	}
	try await Task.all(tasks)
}
```

A task is **structured**:

- A task can't be copied: assigning it, passing it to `Task.all`, storing it in a collection or sending it through a `Channel` moves it, and the previous name can't be used anymore.
- `await task` waits for the result and consumes the task. A sequential loop can [take the tasks of an array](/advanced/memory-management#iteration-and-ownership) at its last use and await them in order. A borrowed loop variable or a module-level value read by a function cannot give up its task.
- **Leaving its scope cancels a task and waits for it.** A task that is still running when the value holding it is destroyed is cancelled, so nothing keeps running unnoticed.
- A `start` whose task is not kept (a `start` statement) is **detached**: it runs to its end, independently of the scope that started it. Since nobody awaits it, it can't have `throws` (handle its errors with `catch` inside), and like an [escaping closure](/functions/defining-functions#closures), it owns its arguments and captures under the [storage rules](/advanced/memory-management#copies-moves-unique-values-and-shared-handles): ordinary values copy, collections move at last use or require explicit `copy`, and a unique value moves in whole: the task destroys it at its end. It owns values, never the starter's places: it can't be given an argument for a reference parameter (`item: Item in items`, `CONC017`: keep the task and await it, or declare the parameter without `in`), nor capture a reference to a value it doesn't copy. So it uses no local value and no requirement, nor owns a task that does (`start relay(start upload(local))`, or `start relay(task)` with `task` started on `local`: the task given moves into it with what it uses, `CONC017`), and doesn't reserve the module-level values it modifies: other code sees its changes after each `await`. Since it changes its own copies, a place given to a parameter its function changes (`start bump(counter)`, `bump` declaring `mutates counter`; a method's `mutates self` receiver too) is refused, the change would be lost (`REF021`): keep the task and await it, or give it its own value (`start bump(copy counter)`); a unique value moves into the task and a `Mutex` or `Channel` is shared, so both are accepted. The program waits for its detached tasks before it exits. In a [component](/advanced/components#tasks), such a task belongs to the instance instead: it uses the values of the component and is cancelled with it.

After all detached tasks finish, the program destroys its module values. Starting a detached task during this cleanup stops the program, even when a function called by `destroy` starts it. Start the task earlier, while the module values it may need are still alive. A local value destroyed before cleanup can still start a detached task.

### Cancelling a task

A task you no longer need should be cancelled, rather than abandoned:

```fa
let task = start slowOperation()

if userCancelled {
	task.cancel()
}
```

- Cancellation is cooperative: a task stops at a suspension point (an `await`). The values it owns are destroyed as at the end of a scope, and the tasks it owns are cancelled in turn.
- `cancel()` waits for the task to stop. Since tasks share one thread, a task that is cancelled is usually not running: it stops at the `await` where it is suspended, immediately. A task cancelled while it runs (by code it calls) runs on to its next wait (an `await` that suspends it) or to its end, and stops there.
- Awaiting a cancelled task throws `Cancelled`. The compiler adds `Cancelled` to the errors of an `await` unless its task is fresh: made in the function's own flow (a `start`, a `let` of one, the value of a block, of both branches of an `if` or of a loop, a direct call of a function whose every returned task is fresh, the result of a `Task.` function) and reached by no `cancel()` of that flow, made directly or by code that may run before the `await` (a `watch` block, a `derived` value, a started block, a function that cancels it and may have been called or given as a value). Every other task is received: a parameter or a binding of its pattern, a task read from a place (`workers.pop()`, a field), a `mutable` variable, the result of a function value, the value of a task of a task. Code the function doesn't see may have cancelled it, so its `await` may throw `Cancelled`.

### Tasks and references

Parameters are references, also for a started function: while a task runs, it uses the values passed to it. The effects of the started function apply to the caller's references at the `start`: the references they invalidate are invalidated there, as for a call. Then, until the task ends (it is awaited, cancelled, or the value holding it is destroyed), a value can't be modified if the task reads it, and can't be used at all if the task modifies it (see [reference checking](/advanced/reference-checking#tasks)):

```fa
async function main = () => {
	mutable scores: Array<Integer> = [1, 2, 3]

	let task = start uploadScores(scores) -- `uploadScores` reads `scores` in the background
	scores.push(4) -- error: `scores` is read by `task`: await it first

	await task
	scores.push(4) -- valid: the task is finished
}
```

A task uses:

- the arguments of the started call,
- the local values a `start do` block uses,
- its [requirements](/advanced/requirements#requirements-and-concurrency).

The effects of a `start do` block are effects of the function that starts it, which declares them like the effects of a function it starts (`mutates completed` for a block doing `completed += 1`).

**Module-level values are shared.** Tasks take turns, and each one reads the present value. So the code around a task can use the module-level values that the task changes, and several tasks can change the same one:

```fa
state loaded = 0

async function load = (name: String) mutates loaded => {
	await fetchPage(name)
	loaded += 1
}

async function loadAll = () mutates loaded => {
	let first = start load("home")
	let second = start load("about")
	console.log(loaded) -- valid: no task has run yet
	await first
	await second
}
```

**Shared values are the exception**: the methods of a `Mutex`, an atomic or a `Channel` don't declare `mutates self`, so several tasks can use the same one at once (see [shared values](#shared-values)).

A task can't outlive the values it uses. Its data must belong to the caller, or to the task itself:

```fa
async function startUpload = (): Task<Void> => {
	let scores = [1, 2, 3]
	start uploadScores(scores) -- error: the task uses `scores`, which is destroyed when `startUpload` returns
}

async function startUploadOwned = (): Task<Void> => start do {
	let scores = [1, 2, 3] -- owned by the task
	await uploadScores(scores)
}
```

The same holds wherever a task goes: the value of a block, a value returned, a value stored into something declared outside the block of what the task uses. In the same scope, declare the borrowed values before the task’s holder. [Destruction runs in reverse order](/advanced/memory-management#lifetimes-and-destruction), even on an early exit. A number given to a started function is copied when the task starts, so it never limits where the task goes:

```fa
async function main = () => {
	let task = do {
		let scores = [1, 2, 3]
		start uploadScores(scores) -- error: the task uses `scores`, which is destroyed at the end of its block
	}
	mutable tasks: Array<Task<Void>> = []
	for index in 0..3 {
		tasks.push(start uploadPage(index)) -- valid: `index` is copied when the task starts
	}
}
```

A value written in the call belongs to the started task, so a task that task hands back can't use it: `start pass(Point { x = 1, y = 2 })` is an error when the task `pass` returns may use its parameter (declare the point first).

A task ends with the longest-lived value that may hold it, not with the name it was first given: a task stored into a collection declared outside its block keeps using its values after the block, until the collection is destroyed or the task is awaited:

```fa
async function main = () => {
	mutable scores = [1, 2, 3]
	mutable tasks: Array<Task<Void>> = []
	do {
		let task = start uploadScores(scores)
		tasks.push(task)
	}
	scores.push(4) -- error: `scores` is read by `task`, still held by `tasks`
}
```

A function that returns a task using its parameters lends that task its arguments: the result of the call uses them as a `start` written at the call would, until it ends.

A task given to a function that only awaits or cancels it ends in the call: the result of the call doesn't hold it, nor what it uses. A task given otherwise (returned, stored, given on) may be held by the result. A function that keeps a task it is given where its caller can't see it (through a `Mutex`, into a `Channel`, to a function value, to a detached `start`) may keep it anywhere: the task can't use the values of the caller's function (`push(channel, start upload(scores))` is an error when `scores` is a local; give the task values it owns).

An `await` or a `cancel()` ends the task its operand certainly gives: a name that may hold either of two tasks (`let either = if flag { first } else { second }`, or `current = first` in a branch) ends neither `first` nor `second`. Assigning a new task to a variable cancels the one it held, which then uses nothing. Cancelling one field releases the record’s borrows only when no other field of the original result can hold a task. Awaiting a task whose value may be a task (a `Task<Task<Integer>>`, or a `Task<Item>` in a generic function) ends nothing: the task it gives still uses what the first one was given, until it ends in turn.

```fa
function startUploading = (scores: Array<Integer>): Task<Void> => start uploadScores(scores)

async function main = () => {
	mutable scores: Array<Integer> = [1, 2, 3]
	let task = startUploading(scores)
	scores.push(4) -- error: `scores` is read by `task`: await it first
	await task
}
```

A task that uses no local value, because it only receives copies or owns its data, can be returned, stored and awaited anywhere.

At each `await`, other tasks may run and modify the module-level values. So after an `await`, the references into module-level `mutable` values must be declared again, and what the compiler knew about them ([narrowing](/control-flow/conditionals#when-narrowing-ends), ranges) is forgotten. The same goes at each new iteration of a loop of an `async` function or of a `start do` block, which may let other tasks run (see [letting other tasks run](#letting-other-tasks-run)).

A function keeps what it knows about its parameters while it waits, so a module-level value that can change can't be given to code that waits, an awaited `async` call (a method's receiver too) or a kept task: other tasks could change it meanwhile (`REF013`). Give it a copy (`copy names`), keep the value in a local or a `Mutex`, or read the module-level value in the function. Not lent: a value given by copy (a number, the arguments of a detached `start` or of an action), a worker, a `Mutex`, `Channel`, `AtomicInteger` or `AtomicBoolean` (a copy is the same object), and a value of the top level of a program that no function nor [`watch` block](/advanced/reactivity#watch-blocks) of its file changes, given by the top level. Likewise a loop over such a value can't wait in its body ([`REF012`](/advanced/reference-checking#iteration)).

### Letting other tasks run

Tasks take turns: a task keeps the thread until it waits. So that one long task can't stop the others (a request computing for a long time must not block the other requests of a server), a loop of an `async` function or of a `start do` block lets the other tasks of its thread run when its turn has lasted more than a few milliseconds: an iteration of the loop then waits for them, like `await Task.yield()`.

```fa
async function handleReport = (rows: Array<Row>): Report => {
	mutable report = Report { total = 0 }
	for row in rows {
		report.total += compute(row) -- other requests are served between iterations, when this one takes long
	}
	report
}
```

A loop of a function that isn't `async`, and every loop of a blocking call, never lets other tasks run: synchronous code runs at full speed, and keeps the thread until it ends. To let other tasks run from such code, `await Task.yield()` from an `async` function, move the work to a [worker](#2-workers), or use a [parallel iteration](#1-parallel-iterations) in a native executable. A loop over a module-level `mutable` or `state` value that other tasks may change keeps the thread too, with the loops inside it: nothing changes the collection while it iterates (loop over a copy, `for name in copy names`, to let the other tasks run).

| Member | |
| --- | --- |
| `task.cancel()` | cancels the task (see [cancelling a task](#cancelling-a-task)) |
| `Task.yield()` | async: lets the other tasks of the thread run, then continues; does nothing in a blocking call |
| `Task.all`, `Task.any`, `Task.settled` | combine tasks (see [awaiting several tasks](#awaiting-several-tasks)) |

### Awaiting several tasks

The `Task` type provides combinators. They are plain functions that take tasks and return a new `Task`, which is awaited like any other. Discarding that result at the end of a statement cancels the tasks it still owns.

```fa
let responses = try await Task.all(tasks)   -- every result, or the first error
let fastest = try await Task.any(tasks)     -- the outcome of the first task to finish
let outcomes = await Task.settled(tasks)    -- the outcome of every task, errors included
```

| Combinator | From an `Array<Task<T> throws E>` | Notes |
| --- | --- | --- |
| `Task.all` | `Task<Array<T>> throws E` | results in the order of the tasks; on the first error, the other tasks are cancelled |
| `Task.any` | `Task<T> throws E` | the result or the error of the first task to finish; the other tasks are cancelled |
| `Task.settled` | `Task<Array<T \| E>>` | never fails: each outcome is a result or an error, checked with `is` |

A cancelled input counts as an error. Add `Cancelled` to `E` unless the compiler can prove the inputs are fresh. A literal of [fresh tasks](#cancelling-a-task) qualifies, as do a local array built from one by pushing only fresh tasks and the result of a function whose tasks are all fresh. A collection received as an argument may contain a cancelled task. With `Task.settled`, cancellation appears in that task's position in the result.

When the tasks give no result (`Task<Void>`), `Task.all` gives a `Task<Void>`, and `Task.settled` gives `none` for each success.

`Task.all` and `Task.settled` return an empty array for an empty input. `Task.any` throws `Cancelled` in that case, so handle it unless the compiler can also prove that the array is nonempty.

The tasks are moved into the combinator. For example, to fetch two resources at the same time:

```fa
async function loadPage = (): Array<Response> throws HttpError => {
	try await Task.all([
		start fetchData("https://api.example.com/header")
		start fetchData("https://api.example.com/content")
	])
}
```

### Synchronous programs

This option is planned: today each program is built with what it uses, so a program that starts no task and never waits has no event loop.

A program that never starts a task nor awaits something that may wait doesn't need an event loop: the compiler builds it as one blocking call of its entry. When the `asynchronous` option of the [build configuration](/architecture/configuration#build) is not set, the compiler decides from the program itself:

- a program that starts a task (`start`), or awaits a call that may wait (a timer, the network, a channel, a mutex, a worker), is asynchronous;
- a program whose `async` functions never wait (`async function main` that only computes) is not.

`fa build -v` says which mode a program builds in, and why. Forced off (`asynchronous = false` or `--asynchronous=false`), a program that starts tasks still works, but each task runs to its end as soon as it is started: the compiler warns that the output order may change.

## Errors

Async functions declare and propagate their errors exactly like every other [function](/values/errors): with `throws` in the signature, `try` to propagate, and `catch` to handle. There is no rejected promise and no unhandled error.

`try` is written before `await`:

```fa
async function loadProfile = (id: Integer): Profile throws HttpError | ParseError => {
	let response = try await fetchData("/users/{id}")
	try parseProfile(response.body)
}
```

Errors are handled with `catch`, as in synchronous code:

```fa
async function showProfile = (id: Integer) => {
	let profile = await loadProfile(id) catch error => when error is {
		HttpError => defaultProfile
		ParseError => {
			console.log("Bad payload: {error.toString()}")
			defaultProfile
		}
	}

	console.log(profile.name)
}
```

The errors of a started function are raised when its task is awaited: `try await task` propagates them, and `await task catch error => ...` handles them.

## Multithreading

Fa provides several approaches to multithreading, each suited to different use cases.

### 1. Parallel iterations

**Available on the native target only.**

Use the `parallel` keyword in `for` loops to spread the iterations across the CPU cores:

```fa
let numbers = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]

-- One after the other
mutable results: Array<Integer> = []
for number in numbers { results.push(expensiveComputation(number)) }

-- At the same time: each iteration writes to its own index
mutable computed = copy numbers
for parallel number, index in numbers {
	computed[index] = expensiveComputation(number)
}

-- An iteration can also change its own item
for parallel number in computed { number *= 2 }

-- With a number of threads
for parallel(threads = 2) number in numbers {
	console.log(expensiveComputation(number))
}
```

The loop gives groups of iterations to the threads, and the thread that runs it takes its part. The next statement runs once all of them have ended. Without `threads`, or with zero, there is one thread per core. A parallel loop inside another one runs on the thread of its iteration, and one inside a `watch` block or a `derived` value runs on the thread that records what it reads.

It works on every collection, and on a range written with its end, like `0..count`. A string, an iterator and an open range have no known number of iterations.

The body follows these rules:

- **Reads**: it can read any value that no iteration changes.
- **Writes**: it can only change
	- its own item, through the loop variable, when the collection is `mutable`,
	- what is at its own index, `target[index]` or a place inside it like `target[index].score`, where `index` is the index of the loop. When the compiler can't prove that `index` is in bounds of `target`, the write is `try target[index] = ...`,
	- a [shared value](#shared-values),
	- what the body itself declares.
- **Calls**: a function that the body calls follows the same rules, and can only change what the iteration gives it. When it is called through a value, like `handler.run()`, it counts as any function with the same parameters. It then changes no module value if the type of `run` declares none with [`mutates`](/functions/defining-functions#mutating-parameters). `console` output is allowed, and the lines of the iterations come in any order.
- **Not allowed** (`CONC022`): `break`, `return`, `await`, `start`, `watch`, a `derived` value, and any use of a task made outside, like `task.cancel()`. `continue` ends the iteration.
- **Errors**: the body can fail. The loop then gives the error of the first iteration that fails, in the order of the collection, as an ordinary loop does. Those before it all run, and some of those after it can have run too.

The compiler refuses any other change (`CONC023`):

```fa
mutable total = 0
for parallel number in numbers { total += number } -- error: several iterations change it

for parallel number, index in results {
	if index > 0 { number += results[index - 1] } -- error: another iteration changes this item
}
```

The first loop needs an [`AtomicInteger`](#shared-values), or the function `reduce` below. The second one reads what another iteration writes, so its result would depend on the threads: read a copy made before the loop.

A blocking call can wait for a lock or for a value of a channel, that another iteration gives. When all the threads wait, the program stops with a message. A thread runs the iterations of its group one by one, so when some iterations wait for others, ask for as many `threads` as there are iterations: each one then has its own. A parallel loop inside another one can't have more than its thread.

#### Parallel functions

`std.parallel` has the common operations on an array:

```fa
use { every, filter, map, reduce, some } = std.parallel

let doubled = map(numbers, (number) => number * 2)
let even = filter(numbers, (number) => number %% 2 == 0)
let largest = reduce(numbers, (a, b) => if a > b { a } else { b }, 0)
let hasZero = some(numbers, (number) => number == 0)
let isPositive = every(numbers, (number) => number > 0)
```

- `map` and `filter` keep the order of the items.
- `reduce` combines two items at a time, in an order that depends on the number of items. Use it with an operation whose grouping changes nothing, like an addition of integers or a maximum: the compiler can't check it.
- `some` and `every` can call their function on items after the one that decides.
- The functions follow the rules of a parallel body, and their errors arrive as those of a loop.

For another collection, take its values first: `map(ages.values().toArray(), ...)`.

### 2. Workers

A **worker** owns a state and runs one call at a time. Everything else sends it calls and waits for the answers, so its state never changes under anyone.

#### Defining a worker

Declare a worker like an object, with `Worker` before its fields:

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

It is an ordinary type in an ordinary file. A literal creates a worker with its own state, and `Worker { … }` can only be written in a declaration (`TY007`).

#### Using workers

A public method with `self` is an **action**. Call it, await it or start it like any [async function](#calling-async-functions), even when the method isn't `async`:

```fa
use Stock = folder.Stock

let stock = Stock { available = 1 }
let first = start stock.reserve()
let second = start stock.reserve()
console.log(await second) -- false
console.log(await first) -- true
```

- **The actions of a worker run one after the other**, in the order in which each caller sent them. Two callers can arrive in either order.
- **An action keeps its turn until it ends**, even while it waits. The next one never sees a state half changed.
- **`let` is enough.** `mutates self` says what the action does inside the worker. The handle stays the same, so several actions can be pending.
- **The errors of the method** reach the caller through `await`, like those of any task. What the action changed before it failed stays changed.
- **Only the worker reaches its state.** The others can give the fields to the literal, and can't read them (`E-OBJ-5`) nor assign them afterwards. Public [`state` fields](#observing-a-worker) are an exception for reading.
- **A method with `#`** stays private. Inside, `self.f()` is an ordinary call: it doesn't wait for a turn.
- **The caller computes the default** of an argument that it leaves out. It can't when this default uses `self` or computes a value from another parameter: give the argument (`FN024`). A call inside the worker can always leave it out.

The type is a handle, like a [shared value](#shared-values). A copy designates the same worker, so two objects can share one:

```fa
type Shop = Worker {
	stock: Stock
	state sold: Integer = 0

	async function sell = (self) mutates self => {
		if await self.stock.reserve() { self.sold += 1 }
	}
}

let stock = Stock { available = 1 }
let left = Shop { stock }
let right = Shop { stock }
await Task.all([start left.sell(), start right.sell()])
console.log(left.sold + right.sold) -- 1
```

#### Cancelling an action

A cancellation of the task of an action depends on the turn of this action:

- **Before its turn**, the action leaves the queue and never runs. Its arguments are destroyed.
- **After its turn began**, only the wait ends. The action goes on to its end, and nobody receives its answer.

Neither a cancellation nor an error undoes a change. To stop waiting after some time, use [`Task.any`](#awaiting-several-tasks) with a `sleep`.

A worker lives as long as one of its handles or one of its actions. The program waits for the actions that it sent, then ends. There is no `stop()`: a worker that has to close declares an action for it, with its own errors.

#### What crosses the boundary

A worker can run on another thread. So the fields that you give it, the arguments and the results follow the [storage rules](/advanced/memory-management#copies-moves-unique-values-and-shared-handles). Ordinary values are copied. A collection moves at its last use, or `copy` keeps it:

```fa
type Report = Worker {
	rows: Array<Integer>

	function add = (self, rows: Array<Integer>) mutates self => {
		for row in rows { self.rows.push(row) }
	}
}

let report = Report { rows = [] }
let rows = [1, 2, 3]
await report.add(copy rows)
await report.add(rows) -- the last use: `rows` moves
```

These values stay where they are (`CONC024`):

- a function, a [task](#tasks) and a [subscription](/advanced/reactivity#watch-blocks), which use the values of the code that made them,
- a [unique value](/advanced/memory-management#copies-moves-unique-values-and-shared-handles), whose owner has to destroy it,
- a [pointer](/advanced/foreign-code) and a [reference](/advanced/owned-references),
- a [shared value](#shared-values) on JavaScript, whose threads share no memory. On native, both sides use the same one,
- the inside of a worker, like `self` in the result of an action. Give a handle or a copy of some fields.

An action has its own copy of an argument, so it can't change that of the caller: a parameter with `mutates` is refused in the call (`CONC024`). Give the new value as the result.

An action can't use a module value that can change, even through the functions that it calls (`CONC025`). Give it the value as an argument. It can't declare [requirements](/advanced/requirements#requirements-and-concurrency) either.

#### Workers that wait for each other

A worker that waits for an action of another one keeps its own turn. If the other one waits for it too, neither can go on. The compiler refuses the types of workers that could (`CONC026`):

```fa
type Buyer = Worker {
	seller: Seller
	async function buy = (self) => { await self.seller.sell() }
}

type Seller = Worker {
	buyer: Buyer? = none
	function meet = (self, buyer: Buyer) mutates self => { self.buyer = buyer }
	-- error: `sell` and `buy` could wait for each other
	async function sell = (self) => { await self.buyer?.buy() }
}
```

**Waiting for an older worker is always safe.** Without `meet`, nothing changes `Seller.buyer` after the creation. So each worker only waits for one that existed before it, and no cycle is possible. The compiler then accepts both types. In the same way, the nodes of a tree can wait for each other:

```fa
type Node = Worker {
	value: Integer
	children: Array<Node> = []

	async function sum = (self): Integer => {
		mutable total = self.value
		for child in self.children { total += await child.sum() }
		total
	}
}
```

The compiler accepts such a wait when the action reads the other worker from a field of its own, directly or in a loop, and when no method of the type changes this field. A worker received as an argument, as a result or as the parameter of a lambda can be a newer one, so a cycle of types that needs it is refused.

To break a cycle, start one of the actions without keeping its task, or let the caller do both. A `Mutex`, a semaphore or a channel can still make two workers wait for each other.

#### Limiting the calls

The queue of a worker has no limit. A caller that awaits each action has only one in the queue. A caller that starts them without waiting can be faster than the worker, and the queue then takes more and more memory. Take a permit of a [`Semaphore`](#semaphores) before each action:

```fa
use { Permit, Semaphore } = std.concurrency

let places = Semaphore { limit = 10 }

async function write = (line: String, _place: Permit) => { await log.write(line) }

for line in lines {
	let place = await places.acquire() -- waits while ten lines are on their way
	start write(line, place)
}
```

The permit moves into the task, which gives it back once the worker has answered.

#### Where workers run

The runtime places the workers. It opens up to one thread for each core of the processor as the workers get actions. You can create thousands of workers: each one costs its state and a queue.

- **An action that waits** leaves the thread to the other workers.
- **An action that computes for a long time** delays the workers of the same thread. An async one lets the other workers run at each iteration of its loops, [as any task](#letting-other-tasks-run).
- **A blocking call to an action** works on native only (`CONC020` elsewhere). The other workers of the thread still run while it waits.

A worker without any action takes no thread from the others. On native, its next action goes to a thread that is free. On JavaScript, a worker keeps the thread of its first action, chosen among those with the fewest actions at this moment.

In a page and on Bun, each thread is a `Worker` of the platform, which runs the script of the program again. An action never keeps the thread of the page, so the page still answers while a worker computes. Three things differ from native:

- **Everything that crosses is copied**, even a collection that moves. Give a large value once, and let the worker keep it.
- **An action leaves at the next wait of its caller.** `start` alone doesn't send it: a function that starts an action and then computes for a long time delays it.
- **An action has no document.** It can compute, wait and use the network, and gives its result to the page.

A page with a [content security policy](https://developer.mozilla.org/docs/Web/HTTP/Guides/CSP) has to accept `worker-src blob:`.

#### Observing a worker

The others can read a public `state` field, and follow it like any [reactive value](/advanced/reactivity):

```fa
type Stock = Worker {
	state available: Integer

	function reserve = (self): Boolean mutates self => {
		if self.available == 0 { return false }
		self.available -= 1
		true
	}
}

let stock = Stock { available = 2 }
derived isSoldOut = stock.available == 0
watch { console.log(stock.available, isSoldOut) } -- 2 false
await stock.reserve() -- 1 false
await stock.reserve() -- 0 true
```

A read gives what the last action known here left in the field. It never waits.

- **An action shows its changes together, at its end**, even when it fails. The states between two waits stay in the worker.
- **After `await stock.reserve()`**, the field is at least as recent as this action. After an action of another worker that used the stock, nothing is promised.
- **The value can be out of date** as soon as you read it, and an observer can miss some of the values. Let the action check what matters, as `reserve` does.
- **The field must hold a simple value** (`CONC024`): a number, a text, a Boolean, a member of an enumeration, or a choice between them. Give anything else with a method.
- **A `watch` block inside an action** ends with it. A worker can't keep a subscription.

Two observers that send actions to the worker that they follow can go on without an end. No error reports it.

#### Many workers of one type

There is no pool of workers. Several calls to one worker always reach the same state. To share independent jobs between several workers, keep them in an array and give each one its part:

```fa
type Resizer = Worker {
	function resize = (self, image: Image): Image => reduce(image, 0.5)
}

async function resizeAll = (images: Array<Image>): Array<Image> => {
	let resizers = [Resizer {}, Resizer {}, Resizer {}, Resizer {}]
	mutable tasks: Array<Task<Image>> = []
	for image, index in images {
		tasks.push(start resizers[index %% 4].resize(copy image))
	}
	await Task.all(tasks)
}
```

On native, a [parallel iteration](#1-parallel-iterations) is simpler when the program only has to compute.

## Channels

A channel moves values between tasks. It is the preferred way for concurrent code to communicate.

### Producer-consumer

```fa
use { Channel } = std.concurrency
use { sleep } = std.time

async function producer = (channel: Channel<String>) => {
	for index in 1..=100 {
		-- The error says that the channel was closed.
		await channel.send("Item {index}") catch _error => return
		await sleep(100) -- simulate work
	}
	channel.close()
}

async function consumer = (channel: Channel<String>, id: String) => {
	while let item = await channel.receive() {
		console.log("Consumer {id} received: {item}")
		await sleep(50) -- simulate processing
	}
}

async function main = () => {
	let channel = Channel<String> { capacity = 10 }

	-- Start the producer and the consumers, then wait for all of them
	await Task.all([
		start producer(channel)
		start consumer(channel, "1")
		start consumer(channel, "2")
	])
}
```

`receive` returns an optional, which is `none` once the channel is closed and empty, so the `while let` loop ends when the producer is done. See [loops](/control-flow/loops).

Giving channels a capacity applies back-pressure: when a channel is full, `send` waits until a consumer receives a value.

### Fan-out and fan-in

Several consumers can receive from the same channel: each value is received by exactly one of them (**fan-out**). Several producers can send into the same channel (**fan-in**).

```fa
async function processJobs = (jobs: Channel<Job>, reports: Channel<Report>) => {
	while let job = await jobs.receive() {
		await reports.send(process(job)) catch _error => return
	}
}

async function main = () => {
	let jobs = Channel<Job> { capacity = 16 }
	let reports = Channel<Report> { capacity = 16 }

	-- Fan-out: three tasks take jobs from the same channel,
	-- fan-in: and send their reports into the same channel.
	-- The reports are closed once every job is processed.
	let processing = start do {
		await Task.all([
			start processJobs(jobs, reports)
			start processJobs(jobs, reports)
			start processJobs(jobs, reports)
		])
		reports.close()
	}
	let loading = start do {
		for job in loadJobs() {
			await jobs.send(job) catch _error => break
		}
		jobs.close()
	}

	while let report = await reports.receive() {
		console.log(report)
	}

	await loading
	await processing
}
```

The jobs are sent by a task of their own. If `main` sent them all before it reads the reports, every task would wait as soon as both channels are full.

### The `Channel` type

| Member | |
| --- | --- |
| `Channel<T> { capacity = 16 }` | creates a channel; without `capacity`, it has no limit |
| `send(value)` | async: waits while the channel is full; `throws ChannelClosed` when the channel is closed |
| `receive()` | async: the next value, or `none` once the channel is closed and empty |
| `trySend(value)` | sends without waiting; returns `false` when the channel is full or closed |
| `tryReceive()` | receives without waiting; `none` when no value is ready |
| `close()` | no value can be sent anymore; the values already sent can still be received |

- The values keep the order of the calls that sent them, and go to the receivers in the order of their calls. A call that doesn't wait, like `tryReceive`, never takes the value of a task that waited before it.
- `close()` refuses the values that still wait for a place: their `send` throws `ChannelClosed`.
- The receiver gets its own copy of the value.
- A task that is cancelled while it waits sends nothing and takes nothing.
- `T` can't be a unique type, like a `Task` or a type with `destroy` (`CONC021`): a value that stays in a channel would have no owner to end it.

## Shared values

The **shared types** of `std.concurrency` are `Mutex<T>`, `Semaphore`, `AtomicInteger`, `AtomicBoolean` and `Channel<T>`. Several tasks can change the same shared value, which is a compile error for any other value.

- **They are handles.** A copy of a shared value designates the same mutex, semaphore, atomic or channel, which lives as long as one of its handles does. An object that contains one can be copied too: both objects then share it.
- **Their methods don't declare `mutates self`.** So `let` is enough to declare one, a function that receives one declares no effect, and a function that is kept, like the handler of a server, can use one of the module.
- **Only their methods reach their contents.** `mutex.value` is an error outside a lock (`E-OBJ-5`). A shared value has no equality (`E-CMP-1`), no text (`E-STR-12`) and can't be a key (`CL020`). In a union, its only companion is `none` (`TY040`).
- **Nothing follows their changes.** A `watch` block or a component that reads one doesn't run again when it changes. Copy what you read into a `state`. A `derived` value can read one, and can't change it (`REA002`).
- **They own ordinary data.** The contents can't be of a unique type (`CONC021`).

Two shared values that contain each other are never freed on native targets, because each one keeps the other alive.

### Mutexes

A `Mutex` protects a value. `lock` waits until no other task has the value, then gives it to a function:

```fa
use { Mutex } = std.concurrency

type Stats = {
	visits: Integer
	errors: Integer
}

async function recordVisit = (stats: Mutex<Stats>) => {
	await stats.lock((guard) => { guard.value.visits += 1 })
}

async function main = () => {
	let stats = Mutex<Stats> { value = { visits = 0, errors = 0 } }

	await Task.all([
		start recordVisit(stats)
		start recordVisit(stats)
	])

	let visits = await stats.lock((guard) => guard.value.visits)
	console.log(visits) -- 2
}
```

The function changes `guard.value` in place. Its result is the result of `lock`, and its errors are those of `lock`. The lock ends with the function, whichever way it ends: a result, an error or a cancellation. So there is no `unlock` to forget, and nothing can use the value after the lock.

The function can wait, and it keeps the lock meanwhile. This is what makes a mutex useful between the tasks of one thread, which can only change a value under each other when they wait:

```fa
use { Mutex } = std.concurrency

async function renew = (token: Mutex<Token>): String throws HttpError => {
	-- The other tasks wait for the new token, instead of asking for one each.
	try await token.lock((guard) => {
		if guard.value.isExpired() {
			guard.value = try await askToken()
		}
		guard.value.text
	})
}
```

| Member | |
| --- | --- |
| `Mutex<T> { value = … }` | creates a mutex that protects this value |
| `lock(change)` | async: waits for the lock, in the order of the calls, then gives the result of the function |
| `tryLock(change)` | async: calls the function if no task has the lock; returns whether it did |

A function that asks for the lock that it already has waits for itself. When every task waits like this, the program stops with an error. Keep the function short, and take several locks in the same order everywhere.

### Semaphores

A `Semaphore` lets a limited number of tasks go on at once. `acquire` waits for a place and gives a permit. The place is free again when the permit ends:

```fa
use { Semaphore } = std.concurrency

let downloads = Semaphore { limit = 4 } -- at most four downloads at once

async function download = (url: String): Response throws HttpError => {
	let _permit = await downloads.acquire()
	try await fetchData(url)
}
```

| Member | |
| --- | --- |
| `Semaphore { limit = 4 }` | creates a semaphore that gives four permits |
| `acquire()` | async: waits until a permit is free, in the order of the calls, then gives it |

- A `Permit` is a [unique value](/advanced/memory-management#copies-moves-unique-values-and-shared-handles). It ends with the scope that holds it, or with the task that receives it, whichever way they end.
- A task that is cancelled while it waits takes no permit.

### Atomics

An atomic is a shared number or boolean:

```fa
use { AtomicInteger } = std.concurrency

let counter = AtomicInteger { value = 0 }

counter.increment()
let count = counter.load()
counter.store(42)
let isSwapped = counter.compareAndSwap(42, 100) -- `true` if the value was 42
```

| Member | |
| --- | --- |
| `AtomicInteger { value = 0 }`, `AtomicBoolean { value = false }` | creates an atomic; the value can be left out |
| `load()`, `store(value)` | read and write the value |
| `increment()`, `decrement()`, `add(amount)` | `AtomicInteger` only; return the new value |
| `swap(value)` | writes the value and returns the previous one |
| `compareAndSwap(expected, value)` | writes `value` if the current value is `expected`; returns whether it did |

## Requirements and concurrency

[Requirements](/advanced/requirements) cross `start`: a task started in the background runs on the same thread, and sees the values provided where it was started. A task uses its requirements like its arguments, so a task that is kept can't outlive the block that provides them, and a detached task can't use requirements.

```fa
function announce = (message: String) requires logger: Logger => {
	logger.info(message)
}

async function main = () => {
	provide Logger = {
		info = (message) => console.log(message)
	}

	let task = start announce("Server started") -- `announce` receives the provided `Logger`
	await task
}
```

The same rules apply to a task a function returns. If the function uses a requirement to compute a number and passes only that number to the task, the task can outlive the providing block.

The body of a parallel loop can read the requirements, but not modify them unless they are [shared values](#shared-values).

Requirements do **not** cross worker boundaries. An [action](#using-workers) can't declare any (`CONC024`): to give it a value, pass it as an argument. Its code can `provide` one for the functions that it calls.

## Reactivity and concurrency

[Reactive values](/advanced/reactivity) belong to the thread that declares them. Tasks of that thread can read and write them; pending `watch` blocks run before a task suspends at an `await`. A parallel loop can't change a `state` value nor read a `derived` one. A worker receives a plain copy of it. The others can [follow the public `state` fields](#observing-a-worker) of a worker, each on its own thread.

## What each target supports

| Feature | `native` | `wasm` | JavaScript (`web`, `bun`, `node`) |
| --- | --- | --- | --- |
| `async` / `await` / `start` | yes | yes | yes |
| Blocking calls | see [the primitives](#blocking-calls-and-targets) | see [the primitives](#blocking-calls-and-targets) | see [the primitives](#blocking-calls-and-targets) |
| Workers | yes | planned with this target | yes |
| Blocking calls to an action | yes | planned with this target | no (`CONC020`) |
| Channels between tasks | yes | yes | yes |
| `for parallel` | yes | no (`CONC010`) | no (`CONC010`) |
| `std.parallel` | yes | no (`MOD020`) | no (`MOD020`) |
| `Mutex`, `Semaphore`, atomics between tasks | yes | yes | yes |
| `Mutex`, `Semaphore`, atomics, channels in a parallel loop | yes | — | — |
| `Mutex`, `Semaphore`, atomics, channels shared with a worker | yes | planned with this target | no (`CONC024`) |

The threads of JavaScript share nothing but bytes, so a mutex can't go to a worker there.

Code using a feature that is not available on a target fails to compile for this target, rather than silently degrading. To branch on the target, use a [compile-time](/advanced/metaprogramming) `@if`:

```fa
@if std.build.target is "native" {
	for parallel item, index in items {
		results[index] = process(item)
	}
} @else {
	for item, index in items {
		results[index] = process(item)
	}
}
```

## Best practices

1. **Use the right tool for the job**:
	- `async` / `await` for I/O-bound operations,
	- parallel iterations for CPU-bound data processing,
	- workers for a state that several tasks use.

2. **Send messages rather than sharing state**:
	- prefer channels over shared memory,
	- use immutable data when possible: Fa's copy semantics make this the path of least resistance,
	- use Fa's built-in synchronization primitives when sharing is needed.

3. **Handle errors explicitly**: errors of async functions are typed like any other error, and are propagated with `try await` or handled with `catch`.

4. **Bound your concurrency**:
	- await the actions of a worker, or limit how many are pending: its queue has no limit,
	- give channels a capacity, so that a slow consumer applies back-pressure,
	- set appropriate timeouts for operations.

5. **Cancel what you start**: a `Task` you no longer need should be cancelled, rather than left to run until the end of its scope.

6. **Test concurrent code under load**: deterministic tests catch logic errors, stress tests catch contention. Test with different numbers of workers, and verify that resources are properly released.

:::implementation
## Implementation details

The [checker](../../design/checker.md#9-level-5) decides which calls wait and what each task receives. The [loans pass](../../design/lowering.md#loans-of-tasks-and-observers) follows the places that a task uses until it ends. The [intermediate representation](../../design/intermediate-representation.md#35-tasks) gives the order of the turns and of a cancellation. The [conformance programs](../../conformance/level-5/) compare the engines.

### Async functions

An async function has one body in the intermediate representation, and each call says how it uses it. An awaited call runs in the task of its caller. It only suspends when something inside waits, so awaiting a function that never waits costs no turn.

Blocking is a mode of the thread. A blocking call runs the same function while the other tasks stand still, and a `start` inside it runs its call to the end at once. Awaiting a task that was started outside stops the program, because this task needs the thread.

### Tasks

`start` binds the arguments and the omitted defaults, then puts the task in the queue. The task owns its frame, its result and the arguments that move into it. The rest stays with its owner, and `CONC018` or `REF013` keeps these places alive and unchanged for long enough.

**Turns.** The [ready tasks](../../packages/operations/src/turns.rs) run in the order in which they became ready. A task that yielded runs after 16 ready tasks at most. A sleeping task becomes ready at the end of its time. A loop of an async function yields once its turn has lasted 4 ms.

**Cancellation.** The wait of the task ends, then its live scopes run their cleanup from the inside out. This cancels the tasks that it owns. No handler of the cancelled task runs. A task that still runs, or that lent a place to one that runs, is cancelled at the end of the turn.

**Combined tasks.** `Task.all`, `Task.any` and `Task.settled` are [functions of the checked program](../../packages/checker/src/tasks/combined.rs) that own the tasks they receive. Their end cancels the tasks that still run, like the end of any scope.

**Detached tasks.** The entry waits for them, then destroys the module values in reverse order. An error that leaves the entry follows the same order and exits with status 1 after the cleanup. A detached `start` checks first whether this cleanup has begun.

### Targets

- [Native code](../../design/native-code.md) uses the coroutines of LLVM. An awaited call that ends without waiting returns like any other call, and the queue learns nothing of it.
- The [JavaScript](../../design/javascript-output.md) uses generators and a queue of its own, without a `Promise` for each call. A program without tasks holds none of this code.
- WebAssembly is planned, with the representation of native code. The host will drive the queue from its event loop.

### Threads

The shared types and the parallel functions are written in Fa in the [library](../../packages/std/library/), over one type of the compiler and one kind of loop: see [threads](../../design/threads.md).

- `for parallel` compiles its body into a function of its own, which receives a group of iterations. The [loans pass](../../design/lowering.md#rounds-of-a-parallel-loop) proves that no iteration touches what another one changes. The [conformance programs](../../conformance/level-7/parallel/) show the rules.
- An action is a task of its worker. A [message](../../design/threads.md#workers) gives it to the thread of the worker, with values that belong to it. The end of the action sends its result back the same way.
- A thread knows what a worker shows by a copy of its own, which a message brings up to date.
- A shared handle has an atomic count.
- A task never crosses a thread.
- A target can lack a blocking version of a primitive. The checker will follow the calls that block to report it.
:::
