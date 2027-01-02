# Compiler journal

[Level 6 results](tasks/Implement%20language%20level%206.md) · [Level 5 results](tasks/Implement%20language%20level%205.md) · [Incremental builds](tasks/Reuse%20compilation%20results%20across%20edits.md) · [Level 4 results](tasks/Implement%20language%20level%204.md) · [Level 3 results](tasks/Implement%20language%20level%203.md) · [Level 2 results](tasks/Implement%20language%20level%202.md) · [Level 1 results](tasks/Implement%20language%20level%201.md) · [Task views](tasks.base) · [Architecture](compiler-architecture.md) · [Language decisions](decisions.md)

Entries are grouped by date, newest first. Each test count describes the tree checked at that point. Use `just tasks list --status todo` for current work. The original review notes and experiments through 20 December remain available with `git show e971f59be:design/journal.md`.

## 2027-01-02

### Results that commands share

Rust formatting, Clippy and the complete suite passed · 456 tests in Fa passed

The compiler in Fa keeps its [results in a cache](incremental-compilation.md#between-commands): the next commands, other work trees and a continuous integration start from them. An edit only costs what it reaches, in the check, in the code and in the tests. The [measures](incremental-compilation.md#the-compiler-in-fa) compare the usual commands before and after, on the sources of the compiler.

What took most of the work is to know when a result is still right:

- **9,072 series of random edits** on the conformance programs compare a check from the records with a check of everything, and 113 projects compare whole commands with a cache and without. No difference remains. They found most of the errors of the first versions, and two older defects: a loop stopped its check after an error in its body, and the types of a cycle kept the identity of the one that the program read first.
- **The results of a file do not depend on the program.** Symbols, types, messages and layouts are named by identities, so the packages of a workspace share them.
- **An error stays in the body that has it**, in both compilers. Its callers are checked with the result that the function writes, so they show their own errors at the same time, and their files keep their records.

What made the commands faster beside the cache:

- the test files of a source root are one program, and the tests whose result only depends on their code run at the same time;
- the programs of a command are compiled at the same time, in the order that lets them share the most;
- the copies and the equalities of large types are functions in JavaScript: the script of the compiler goes from 48.3 to 13.6 MB;
- development builds keep their locals out of the memory.

Two ideas were measured and left out. Following the loans again only where a change reaches them saves 0.1 s of 1.9 s for 80 lines. Giving the free cores to [inner parallel loops](<tasks/Share the cores between parallel loops inside one another.md>) saves a fifth of the time, but changes a rule of the language.

Stages 2 and 3 of the compiler are the same. Both compilers write the same code for 7,325 of 7,326 programs, the other one prints a date.

### Lists, texts and comparators that the compiler in Fa missed

Rust formatting, Clippy and the complete suite passed · 392 tests in Fa passed

Stages 2 and 3 of the compiler in Fa are the same. Both compilers write the same code for 7,317 of 7,318 programs (the other one holds the time of its build), and 2,262 conformance programs give the announced result on every engine with the compiler in Fa. The Rust compiler runs 0.9 % more instructions to check the package `formatter`, and the one in Fa takes the same time as before to check itself.

The port of the compiler left [notes about what the language missed](tasks.base). Five of them are done, in both compilers:

- **[A field can leave its owner](../documentation/advanced/memory-management.md)** when the function assigns it again on every path before it ends, throws or waits. `let items = self.items`, then `self.items = []`, copies nothing. The compiler in Fa lost 49 copies, for 0.4 % of its instructions.
- **[`push` takes several items and lists](../documentation/collections/arrays.md#adding-and-removing-items)**, and so does the `add` of pools: `items.push(1, ...others)`. One operation of the IR appends a whole collection, and list literals use it too. Four times faster than a loop in a native program, and the same on Bun.
- **[A closing quote alone on its line](../documentation/values/strings.md#texts-of-several-lines)** gives the margin of a text. The parser removes it, so no later stage changes.
- **[A comparator gives an exact difference](../documentation/collections/arrays.md#ordering-and-deletion)**, so `a - b` orders unsigned numbers.
- **[`PriorityQueue`](../documentation/collections/priority-queues.md)** is the first collection of `std` written in ordinary Fa. It takes the place of the heap that the checker had for itself.

A [correct program](../conformance/level-3/moves/capture-after-move.fa) no longer stops the compiler with an internal error: after `find` has taken an item out of a field, a function that borrows the owner can read its other fields.

The queue met three limits, each with its note: [exchange two items without a copy](<tasks/Exchange two items of an array without a copy.md>), [return a reference into a collection of an item](<tasks/Return a reference into a collection of an item.md>) and [take an argument at its last use](<tasks/Take an argument at its last use.md>).

### A loop can take the items of a local array

`191c58c78` · Rust formatting and Clippy passed · 1,139 tests passed · 1 ignored

Both compilers now let a sequential loop [take whole items](tasks/Give%20the%20items%20of%20a%20collection%20to%20a%20loop.md) at the last use of an array. The [nested loops](../conformance/level-3/moves/iteration-nested.fa) preserve order and add no copies. On an early exit, the loop [destroys the remaining resources](../conformance/level-3/destroy/taken-loop.foreign.fa) once each, in array order. A later read keeps the items borrowed.

The Fa and Rust compilers agreed on the checks for 2,229 programs. With the Fa compiler, 442 programs covering level 3, task ownership and task combinators passed on every engine.

## 2026-12-31

### Faster compilers

Rust formatting and Clippy passed · 1,138 tests passed

Both compilers, the runtime and the generated code lost the copies, the repeated walks and the repeated questions that a profile showed. The answers are the same. On the sources of the compiler written in Fa (160,000 lines), with 4 cores and 8 threads:

| Command | Compiler | Before | After |
| --- | --- | --- | --- |
| Complete optimized build | Rust | 83 to 86 s, 1.7 GB | 20 s, 0.94 GB |
| | Fa | 202 to 207 s, 1.8 GB | 24 s, 1.06 GB |
| `fa check`, two targets | Rust | 25 s, 1.7 GB | 4.4 s, 1.3 GB |
| | Fa | 191 s, 2 GB | 7.0 s, 1.9 GB |

The compiler in Fa now takes less processor time than the Rust one: 7.0 s instead of 7.4 s for the LLVM IR of its own sources, on one core. The Rust one still ends first, because it checks a large program in parts. The one in Fa checks the targets of a package at the same time: it took 11.4 s and 1.07 GB one after the other.

What changed the most:

- **An optimized build joins its files in about 32 [units](native-code.md#optimized-builds)** instead of one for each file. They held 450 times the functions of the types that they share.
- **[A search in the facts](checker.md#69-storage-and-cost)** visits the nearest value first and stops at the bound to prove.
- **Native code** gives the last read of a local its value, grows arrays and texts in place, keeps a small `BigInt` in its slot, and tests before the calls of the runtime that most often do nothing. Every program gains from it.
- **The Rust compiler checks in parts** a program [that uses values of the compiler](incremental-compilation.md#a-clean-build-in-parts), like the compiler in Fa.
- The bounds of an integer type and the notes of a statement are shared. A type of the checker takes 16 bytes instead of 80, and a note 144 instead of 336.
- The answers about a type (what it owns, its text, its size, the functions that it can hold) are kept in the table of types.

Both compilers now give the same executable of the compiler, byte for byte: stage 1, which the Rust one builds, is stages 2 and 3. The linker chose another order for some functions, because the objects had other names.

Six older defects came out, all corrected:

- In an optimized build, a call to the second of two [functions with the same name](../conformance/ir/level-2/same-names.ir) could run the first one. LLVM gives this form of name to its own copies.
- A program checked in parts could take the [local functions](../conformance/modules/level-2/local-functions/main.fa) of a file from a part that had not lowered the code around them. The build then stopped with an internal error.
- On native, the closure [of an element that a component returns](../conformance/ir/level-6/returned-closure.ir) could stay in the frame of the component, which had ended when it ran.
- A build in parts, or after an edit, could refuse a [parallel loop](../conformance/modules/level-7/calls-of-files/main.fa) that a build at once accepts: a function taken from another build forgot which of its calls only change their arguments.
- The pass on loans did not walk the callers through a value again when it learned that a closure [changes what it captured](../conformance/level-7/parallel/captured-changes.fa). The answer depended on the order of the functions.
- A comment after code on its line, with characters outside ASCII before it, could stop the parser or document the next declaration.

Fa has no good answer yet to twelve needs of its compiler. Each one has [its note](tasks.base), like [a large value that nobody changes](tasks/Share%20a%20large%20value%20that%20nobody%20changes.md) or [stored functions in a parallel loop](tasks/Change%20an%20array%20while%20stored%20functions%20read%20their%20captures.md).

### A compiler written in Fa

Rust formatting and Clippy passed · 1,130 tests passed

[`compiler/`](../compiler/README.md) holds the whole compiler in Fa: parser, formatter, checker, lowering, interpreter, both code generators, driver and command. [The architecture](compiler-architecture.md#the-compiler-in-fa) says what it does differently, and [its task](tasks/Self-host%20the%20Fa%20compiler.md) says what remains.

- It gives the answers of the Rust compiler on the 948 programs of the checker, down to the text of each message, and passes the 102 tests of the command.
- The 2,222 conformance programs do what they announce on the interpreter and on Bun. They also do it in native code, with the runtime that finds leaks, then optimized.
- Of 6,244 conformance files, 6,243 give the same IR as Rust, or are refused with the same messages. The other one holds the time of its compilation.
- The JavaScript and the LLVM IR are the same bytes as those of Rust on 6,824 IR programs.
- The parser gives the same tokens and the same trees on the 8,046 Fa files of the repository and on 4,261 examples of the documentation.
- It builds itself. Stage 1 comes from the Rust compiler, stage 2 from stage 1 and stage 3 from stage 2: the last two are the same file, byte for byte. It was 2.4 times as slow as the Rust one, until the [pass on speed](#faster-compilers).

Compiling a program of 160,000 lines showed two costs in the Rust compiler:

- Each function had its own copy of the types that it uses, and the pass on loans compared them field by field. It took 17 GB and more than 5 minutes. The functions of a program now share their types, and the build takes 1.6 GB and 87 s.
- The pass on loans walked every function again when a function used as a value changed. It now only walks those that could call it.

### Columnars

Rust formatting and Clippy passed · 1,117 tests passed

This is the last [step of level 7](tasks/Implement%20language%20level%207.md). [`Columnar` and `GrowingColumnar`](../documentation/collections/columnars.md) have the rules of a pool, and native code keeps the values of each field side by side. [The design](native-code.md#columnars) explains it.

- A reference to an object is still one address: the page is aligned on its number of slots, so the address gives the page and the slot.
- A function that receives an object of a columnar is written again for it. Nothing is copied, except for a call through a function value.
- The interpreter and JavaScript run a pool, and learned nothing.
- Over 1,048,576 objects of 64 bytes, a loop that reads one field takes 0.55 ms instead of 3.2 ms in a pool. A loop that changes one takes 1.05 ms instead of 4.6 ms.
- [`OrderedColumnar`](tasks/Keep%20ordered%20objects%20by%20column.md) and [a loop for each page](tasks/Read%20a%20columnar%20page%20by%20page.md) come later.

Two reviews with 320 programs, then 6,000 random programs on the three engines, found six defects, all corrected. Two came from the columnars:

- A function value that starts a task and returns it left this task with a copy of the object.
- A [move out of a columnar](../conformance/level-7/columnars/moved-objects.fa) emptied a copy of the object, so native code released what it owned twice.

The four others were older:

- On native, a local function that used an [optional reference](../conformance/level-3/references/captured-optional-changes.fa) from the code around it received a copy. Its changes could be lost, and `delete` could remove another element. Arrays and pools had this defect since level 3.
- The [end of a pool](../conformance/level-7/pools/destroy-free-slots.foreign.fa) whose elements have a destructor didn't skip the free slots. The program stopped on native, and forgot elements in JavaScript.
- A pool [spread in the arguments of a call](../conformance/level-7/pools/variadic-arguments.fa) stopped the compiler.
- A function called through a value could leave [a task](../conformance/level-5/loans/smaller-types-through-values-errors.fa) or [a `watch` block](../conformance/level-6/functions/converted-through-values-errors.fa) that read a converted argument after the call. Native code then read freed memory. It is now refused, as for a direct call.

The merge with the workers brought one more: a generic function that calls itself with an ever larger type took 8.2 MB of stack in a debug build, for a limit of 8. Each new instance now counts three levels of depth instead of two, and takes 6.6 MB. A [worker can hold a columnar](../conformance/level-7/workers/columnars.fa).

[Two older defects](tasks/Return%20a%20reference%20from%20a%20lambda.md) of references in function types remain. A native test about the order of tasks [can fail on a busy machine](tasks/Keep%20the%20order%20of%20native%20tasks%20on%20a%20busy%20machine.md).

### Waiting for an older worker

Rust formatting and Clippy passed · 1,116 tests passed

The owner answered the last questions about the [workers](tasks/Run%20code%20on%20several%20threads.md#answers-of-the-owner).

- **A worker can wait for an older one, even of its own type.** The chains and the trees of workers were refused (`CONC026`), although their waits can never form a circle. The compiler now accepts a wait [through a field that nothing changes](threads.md#a-cell-with-a-name-and-an-action): the other worker was there first. An action that changes the field, or a worker received as an argument, still makes the cycle an error.
- Only the literal of a worker creates its contents. An action could also build them with `{ … }` or from a record with the same fields, which would have defeated this rule. This is now an ordinary error of type.
- **`Semaphore` is a public type.** The library already had it for `Mutex` and `Channel`. Its limit is now a field, since two calls of `acquire` with different limits would have broken the order of the tasks. Its [documentation](../documentation/advanced/concurrency.md#limiting-the-calls) shows how to limit the calls that wait for a worker, whose queue has no limit.

### Review of the workers

Rust formatting and Clippy passed · 1,115 tests passed

Two agents that didn't write the workers looked for programs with a wrong result. They proved eight defects, all corrected.

On native:

- **Blocking calls of one thread had to end in the opposite order.** Forty stages that pass values stopped as if nothing could go on. Each call now [keeps its stack](threads.md#threads-of-a-native-program). It costs 12 KB in a program with tasks, and a call to another worker takes 1.2 µs instead of 0.8 on two cores.
- The pending blocks of the other workers of the thread waited for the end of a blocking call.
- An observer missed the fields after the 64th.
- A nested loop took threads of its own when the loop outside had a single round.

Elsewhere:

- **A computed default stopped the compiler** when a call of an action left the argument out. The caller now computes it. When it needs `self` or another parameter, the call is refused (`FN024`).
- **An action could give the inside of its worker** in a tuple, an optional or another worker (`CONC024`).
- On Bun, a program could end with status 1 after its success, when a thread that nobody had used was still starting.
- Three refusals of an argument gave the code and the advice of a detached task.

### Parallel loops after an action

Rust formatting and Clippy passed · 1,115 tests passed

On native, every `for parallel` ran on a single thread once a worker had run. Rounds that wait for each other then stopped the program, although [each one should have its own thread](../documentation/advanced/concurrency.md#1-parallel-iterations). The runtime took any other thread for a loop outside this one. Each thread now knows whether it runs a round, so a loop has its threads after an action and inside one, and a nested loop keeps the thread of its round.

A computation in 800 rounds after an action takes 0.42 s instead of 1.86 s on eight cores. New programs cover [both](../conformance/level-7/parallel/waiting-rounds-after-an-action.fa) [places](../conformance/level-7/workers/rounds-in-actions.fa), and ran hundreds of times on one, two and eight cores.

The suite also showed that a [project of level 6](../conformance/modules/level-6/tasks-of-components/screen.fa) can print its lines in another order on a loaded machine, with or without this change: 5 times out of 949 before it, 9 out of 931 after. Its loops wait for a number of turns, which a slow machine changes. It passes alone, and remains to correct.

### Resting workers take no thread

Rust formatting and Clippy passed · 1,115 tests passed

In JavaScript, a new worker went to the thread with the fewest workers, even when these had nothing to do. Two long computations could then share a thread while the seven others were free. The program now counts the actions first. On Bun, two counts of prime numbers beside seven resting workers take 1.10 s instead of 2.01 s.

## 2026-12-30

### Workers on several threads in JavaScript

Rust formatting and Clippy passed · 1,114 tests passed

The workers of a page and of Bun now run on [threads of the host](threads.md#threads-in-javascript), up to one for each core. Before, they took turns on the thread of the program. The language doesn't change.

- Each thread runs the script of the program again, and only its actions. A build still gives one script.
- The messages go through the program, at the end of each turn. So an action cancelled in the turn that sent it never begins.
- The program forgets a worker that nothing holds: after 5,000 workers made one after the other, it still knew 65.
- What `postMessage` refuses crosses too: a long chain, a table, an object with a hidden function.
- An action of `conformance/ir` read the contents of a worker from outside, which the IR never allowed. It is corrected.

Four counts of prime numbers up to 1,500,000 took 0.26 s instead of 0.68 s on Bun. The interpreter and Bun gave the same result on 550 random programs with workers. Pages were tried in Chromium, also from a file, and in Firefox. WebKit doesn't start on this machine, so Safari is not verified.

### Workers

Rust formatting and Clippy passed · 1,113 tests passed

This is the third and last part of the [threads](tasks/Run%20code%20on%20several%20threads.md): [the workers](../documentation/advanced/concurrency.md#2-workers). `Worker { … }` declares a type in an ordinary file, and its public methods become actions. They run one at a time, in the order of the calls, on the three engines. The owner still has [five choices to confirm](tasks/Run%20code%20on%20several%20threads.md#answers-of-the-owner), and no other model has reviewed this part yet.

- An action uses the ordinary `start`, `await` and `Task`. The compiler has one new operation, which sends a call to the queue of its worker.
- A worker keeps its turn while its action waits. Two workers that could wait for each other are therefore refused (`CONC026`).
- A cancelled action never runs if it was still in the queue. Otherwise it goes on without its caller. The program waits for every action that it accepted.
- The others read the public `state` fields of a worker directly, and observers follow them. They change together at the end of each action.
- Native runs the workers on several threads. JavaScript runs them in turns on one, so a long computation still blocks a page.
- The documentation no longer describes `WorkerPool`, `.worker.fa` files and `stop()`.

Besides the conformance programs, 950 random programs gave the same result on the interpreter and Bun, and 310 on the interpreter and native. A server whose handlers share a worker answered 120 clients at once on Bun and native. The main defects found on the way, all corrected:

- In JavaScript, a cancelled action that had not begun showed what the current one was still changing.
- A cancelled receiver could change the place of the next value of a channel. The semaphore of the library now counts and waits in one operation.

### Parallel loops

Rust formatting and Clippy passed · 1,111 tests passed

This is the second part of the [threads](tasks/Run%20code%20on%20several%20threads.md): [`for parallel`](../documentation/advanced/concurrency.md#1-parallel-iterations) shares the rounds of a loop between the cores, in native executables. The workers remain.

- The compiler proves that no round touches what another one changes, also through the functions that it calls. It needs no annotation, and refuses the rest (`CONC022`, `CONC023`).
- The error of a loop is the one of its first round that fails, whatever the threads do.
- `Mutex`, `Channel` and the atomics work between threads with the same Fa code. Each value has a lock only in a program with a parallel loop.
- The documentation described `items.parallel().map(f)`. `std.parallel` replaces it with five functions, `map(items, f)` and the others, written in Fa over the loop.
- On 8 logical cores, `map` with a costly function went from 124 ms to 25 ms. An atomic addition takes about 50 ns, and 230 ns when all the threads want the same one.

Two reviews followed, in two rounds each, with more than 700 programs. The main defects, all corrected:

- A round could change what others read through a function that a record, a parameter or another name holds. The compiler now follows every function that a call can reach, and refuses what it doesn't know.
- An observer around the loop lost what the rounds read, or crashed the program.
- Bounds of a small integer type stopped the compiler, and a huge number of `threads` stopped the program.

Four defects of the checker appeared on the way and are corrected: a loop that reads `items[0]` after a test of the length was refused, a callback without errors made its caller look as if it could fail, a loop variable that was only written counted as unused, and a failed `assert` in a note had no place.

### Shared values between tasks

Rust formatting and Clippy passed · 1,109 tests passed

This starts the fifth [step of level 7](tasks/Implement%20language%20level%207.md), the threads, with [what several tasks can change](../documentation/advanced/concurrency.md#shared-values): `Mutex`, `Channel`, `AtomicInteger` and `AtomicBoolean`. [The design](threads.md) explains it. [The task](tasks/Run%20code%20on%20several%20threads.md) lists what remains: `for parallel` and the workers.

- The compiler has one new type, a counted handle, and three operations to wait and wake. The locks and the channels are 330 lines of Fa in the library.
- `lock` calls a function with the value, instead of giving a guard to keep. The existing rules of callbacks then forbid every misuse of the value.
- The handlers of a server can share a value, which they could not do before.
- An error inside a function of the library is reported where the program asked for this function. An error inside a lambda is no longer hidden by a missing type.

Two reviews followed, and the second one ran 420 programs. The main defects of both, all corrected:

- A value sent while the channel was full could go after a later one, and a task that waited for a value could lose its turn. The channel now keeps the order of the calls.
- A blocking call that waits for a lock or a channel compiled for a page and for Bun, then stopped the program (`CONC020`).
- A `derived` value could change an atomic each time it was computed.
- A recursive type that holds a shared value stopped the compiler.
- In JavaScript, a record read from a lock could stay the same object as the one of the mutex.

### Relations without a reverse side

Rust formatting and Clippy passed · 1,108 tests passed

This ends the fourth [step of level 7](tasks/Implement%20language%20level%207.md). A field that points at an element of a growing pool [needs no reverse side](../documentation/advanced/relations.md#without-a-reverse-side), and can hold several targets in order. This replaces the `link` fields planned in November, with their keyword, their index width and [an analysis of owners](decisions.md#a-relation-needs-a-reverse-side-only-when-its-target-can-disappear). The library got 30 lines, and the rules of relations apply unchanged.

A review ran 290 programs. The main defects, all corrected:

- Two types with the same name inside one owner shared one hidden field, and the compiler stopped with an internal error.
- An index in the source of a loop, such as `for friend in find(towns[0]).friends`, made the checker forget that the loop reads a side.
- A side read from the result of a call whose owner is an item, such as `find(towns[0]).friends.size`, stopped the compiler.
- A type with parameters got a misleading message. It has no relations, and the message now says so.

The [columnars](tasks/Store%20objects%20by%20column.md) move after the threads.

### Relations

Rust formatting and Clippy passed · 1,109 tests passed

The second part of the fourth [step of level 7](tasks/Implement%20language%20level%207.md): [relations](../documentation/advanced/relations.md). The compiler keeps their two sides consistent when the program writes one or deletes an element. [The design](relations.md) explains it. [The task](tasks/Store%20objects%20in%20pools.md) lists its parts.

- The links live beside the collections, not in the elements. So a copy, a printed value, an equality and JSON needed no change.
- The code that links and unlinks is a library in Fa. The engines learned nothing.
- Natively, 100,000 links and removals take 0.2 seconds. A first version with sets took more than a minute.

Two reviews ran 490 programs. The main defects, all corrected:

- An element found through an index that had changed read the links of another owner. A native program could stop with a memory error.
- The targets given to `add` were evaluated after the element was stored.
- A side read empty, without an error, through a type that shows a part of the owner, and in a function that runs later.
- In a function, the name of a loop hid the value of the module with the same name, and the program was refused.

### Pools

Rust formatting and Clippy passed · 1,109 tests passed

This starts the fourth [step of level 7](tasks/Implement%20language%20level%207.md): [`Pool` and `GrowingPool`](../documentation/collections/pools.md), whose elements never move. A reference to an element stays valid until this element is removed, whatever happens to the others. [The design](pools.md) explains it. [The task](tasks/Store%20objects%20in%20pools.md) lists what remains: relations, links and columnars.

- For the engines, a pool is an array with free slots and four more operations.
- For the checker, the moment when an element was added stands where an array has an index. The comparison of two places is the same.
- The rows of a component follow the elements of a pool, even when another element takes a slot in the same turn.

Two reviews ran hundreds of programs. The main defects, all corrected:

- A nested loop forgot what a round of the outer loop had invalidated, with arrays too.
- Two names that had chosen between the same elements at different moments counted as one element, with arrays too.
- A function could remove a part of an element, when a type contains itself.
- In JavaScript, `clear()` on a pool that was lent kept its old free slots.

## 2026-12-29

### Files, HTTP and the clock

Rust formatting and Clippy passed · 1,107 tests passed

This ends the third [step of level 7](tasks/Implement%20language%20level%207.md): [`std.fs`](../documentation/operations/files.md), [`std.http`](../documentation/operations/http.md) and `std.time.now`. A server and a page of one workspace [exchange the values of a type that they share](../packages/driver/tests/page.rs). The [guide of a web server](../documentation/guides/web-server.md) describes what works, without a planned part.

- The library is in Fa. It reaches the machine through [functions without a body](platform.md), which the runtime gives to a native program, and a JavaScript file to Bun or to a page.
- A native program speaks HTTP/1.1 itself, on one thread that waits for every socket. The binary needs nothing but the C library.
- A page and a program on Bun must `await` the network: `CONC020` now also covers Bun.

Writing the tests showed older defects. An `await` of a function that never ends was compiled as a call that keeps the thread.

A review ran hundreds of programs and messages, and had twenty findings. The main ones, all corrected:

- On Bun, a header with a zero character, or a response of status 100, ended the whole server.
- A cancelled native server went on answering the clients that were connected.
- The native server ignored a carriage return inside a line, where a message can hide from another reader.
- The native client wrote its address and its method without a check, and gave the headers of a server to another one after a redirection.
- The two targets understood several addresses and redirections differently. The rules are now in one function of the library, and those of a browser.

### Calls of C

Rust formatting and Clippy passed · 1,100 tests passed

This starts the third [step of level 7](tasks/Implement%20language%20level%207.md): a `.foreign.fa` file [declares functions of C and calls them](../documentation/advanced/foreign-code.md), in native programs and on Bun. A package names the libraries that it needs, and the packages that use it need nothing. [The design](foreign-code.md) explains it.

- A call of C is an ordinary call of a function whose body is in C. The later stages learned one kind of function and one scalar type, the pointer.
- The two engines give C the same bytes. Bun copies a structure or an array into a block before the call, and back after it.
- A function given to C can run at any time. It can't use a `mutable` value of a module, even through the functions that it calls.
- An optional value that has a pointer inside no longer needs a tag in native code. This also makes `String?` and optional functions smaller.

A review had fourteen findings, all corrected. The main ones:

- A `GrowingArray` given to C corrupted the memory of a native program, and so did a `String` that C changes. Both are now refused.
- What C changed in a `state` value did not reach its observers. The [reactivity pass](lowering.md#reactivity-pass) now tells it after the call.
- On Bun, a call that changed an object with more fields than C knows deleted the others.
- A native program that C ends lost the output that waited in its buffer.

### JSON

Rust formatting and Clippy passed · 1,096 tests passed

This ends the second [step of level 7](tasks/Implement%20language%20level%207.md): [`Json.parse`, `Json.stringify`](../documentation/operations/json.md) and `@parseJson`. The compiler [writes the code of each type in Fa](derived-code.md), so the later stages have nothing new. Random types and texts, compared with a model on Python's `json`, give the same results on the three engines.

One review had thirteen findings. The main ones, all corrected:

- Several ordinary types could not be read: a type that holds a generic parameter, a required field that is a union of objects, an integer alone in `@parseJson`.
- An integer written with a fraction or an exponent was rounded: `0.99999999999999999999` gave 1.
- A union whose members can have the same text lost data. It is now refused.
- Types inside one another, and objects of 260 fields, passed the limit of nested code.

It also showed two general costs, that programs without JSON had too:

| Program | Before | After |
| --- | --- | --- |
| Check a type of 100 fields, with a compiler built for development | 49 s | 1.8 s |
| Loop over the 80,000 characters of a native text that is not ASCII | 2.8 s | 6 ms |

[The join of two ways](checker.md) compared each changed integer with all the others, for each arm of a `when`. A position in such a text was counted from its start. A native text now also grows [in its own block](native-code.md#text).

### Compile-time evaluation

Rust formatting and Clippy passed · 1,095 tests passed

This is the first half of the second [step of level 7](tasks/Implement%20language%20level%207.md): `static` values, calls with `@`, `@if`, `@for`, and [types described and rebuilt](../documentation/types/types-at-runtime.md) while compiling. [The design](compile-time.md) explains it.

- The checker asks for a value, the interpreter runs the program that gives it, and the check starts again with the answer. The later stages only see constants.
- What the compiler read is part of the [reuse of results](driver.md#sessions): a changed file, folder or constant checks again what depends on it.
- `fa check` checks a package once for each of its targets, since an `@if` can keep other code for each.

Three reviews tried it. The main findings, all corrected:

- A name could give the wrong declaration when a generic parameter, a local value and a constant had the same one. The declaration further in now counts.
- What an `@if` tested of a constant held after it, in code that other values of the constant also run. It now holds [in the branch only](../documentation/advanced/metaprogramming.md).
- A generic function inside a component gave an internal error, and a condition on a constant of one instance was reported as always true for all of them.
- The type of a large schema was copied for each value that had it: 288 MB for ten levels of nested objects. The [types of the IR](intermediate-representation.md) now share their parts, and the same program takes 113 MB.
- A program could make the compiler work without end. The steps, the memory, the values and the turns of `@for` [have limits](compile-time.md#limits).

### Iterators and blocking calls of a page

Rust formatting and Clippy passed · 1,086 tests passed

This is the first of the [five steps of level 7](tasks/Implement%20language%20level%207.md).

- **[Iterators](checker.md#iterators)**: a chain that starts at `values()` or `keys()` becomes one loop, without an array between two steps. It has no value of its own, so it can't be kept (`CL030`). 420 random programs of 25 chains give the results of their model on the three engines.
- **[Blocking calls in a page](lowering.md#blocking-calls-that-can-wait)**: a call without `await` that can wait is refused (`CONC020`), with the functions that lead to the wait.

Two reviews had fourteen findings. The main ones:

- An argument of a chain could destroy the collection that the chain then read, and a native program read freed memory. It is now refused, like the same argument of a direct method.
- A count whose type excludes 0 gave an internal error, and a chain after `?.` was refused.
- A blocking call could still wait through a default argument, a destructor or the cleanup of a `watch` block.
- An error in the argument of a generic function was reported as a missing generic argument.

### Tasks and long tables in components

Rust formatting and Clippy passed · 1,081 tests passed

The owner questioned three limits that the last report gave as normal. Each one came from the implementation, so all three are gone.

- **Several displays at once.** A kept task reserved each module value that its functions named, so a second display was refused. The tasks now [take turns](../documentation/advanced/concurrency.md#tasks-and-references) on these values.
- **[The tasks of a component](../documentation/advanced/components.md#tasks)** can change what it declares, and end with it. This needs no word in the source.
- **[Long tables in JavaScript](tasks/Look%20up%20sets%20and%20maps%20with%20an%20index%20in%20JavaScript.md)** have an index. One more row after 3,000 takes 30 ms in a page, instead of 680 ms.

Older defects found on the way: a crash for a component with the name of its file, an internal error for a detached task with a lambda that changes a value, a native event handler that used a dangling address, and two false reports (`EFF003`, `W-DECL-2`).

Two reviews had twelve findings, corrected or now stated by the documentation. The main ones:

- A task started by another task of a `mount` or `watch` block was lost: it read the number of its instance in a block that had ended.
- In an expression with an `await`, a value of the component read before the wait differed from one engine to the other.
- A `start do` block did not count as code that changes the values of a module, so a loop over such a value could read it after its change.
- A component could not declare a function that starts itself, and four messages blamed a change where a wait was the problem.

The random displays now start tasks from their rows, in one program out of two. The [programs of the test suite](../conformance/README.md) no longer depend on the speed of Bun: a loop that lasts 4 ms gives its turn, which changed the order of the tasks on a busy machine.

### Review of the displays and of the page

Rust formatting and Clippy passed · 1,081 tests passed

Two reviews tried the components that change and the page. They had 27 findings, all corrected, but two limits that the documentation now states. The random trees had missed them, since their components used few functions, tasks and values that a platform writes.

- **On a display**: an event handler could change what a task uses, a renderer could give a function that it received to code that never hears about the end of the element, two calls in two branches were one instance, and the keys `"1"` and `1` were one row.
- **In a page**: a task that only yields froze the browser, a field kept a text that the program had refused, a page that closed during an event left its values alive, and `export` in a comment of a renderer was read as code.

Two defects were older than the components. A derived value put out of date [by the run of its own reader](../conformance/ir/level-6/changes-what-it-reads.ir) never told this reader again. A `watch` block of the entry file ran twice when this file belonged to a package.

400 random displays, 100 of them after the last correction, give the operations of the model on the three engines, and the pages still show the tree of theirs. The generator now also writes functions of a component that give elements or change its values.

### Components in a page

Rust formatting and Clippy passed · 1,068 tests passed

An application can start with a component. `fa build --target=web` writes [a page and its script](javascript-output.md#39-a-page), displayed by the renderer `dom` or by the one that `package.fa` names. The files of a renderer in JavaScript are functions without a body for the checker, so the page uses the same file of the standard library as the renderers in Fa.

200 random trees, changed by random events, show in Chromium the tree of a model written from the documentation.

`fa check` now checks a package for the first target that it names. It checked every package for Bun, and an application for a page has nothing to display there.

### Components on a display

Rust formatting and Clippy passed · 1,049 tests passed

An instance on a display is [a task that never ends by itself](components.md#5-implementation), and a Fa file of the standard library holds the instances and orders their elements. `mutable property`, `mount` and `keyedBy` work, and `std.ui` gains `TextInput`. A renderer that displays can be written in Fa, so [one project](../conformance/modules/level-6/display/) prints each operation on the interpreter, on Bun and in native code.

100 random trees, changed by random events, print the operations of a model written from the documentation, on the three engines. They showed that the elements of a spread in a `for` had lost the key of their round.

The deep calls of the [depth tests](../packages/checker/tests/depth.rs) overflowed the stack of a debug build once each call looked for changed properties. That code is now in a function of its own, called only when a property changed.

### Components rendered to a value

**Checkpoint** `f104cb6ae`, then the corrections of the second review · Rust formatting and Clippy passed · 1,048 tests passed

A component [is a function](checker.md#components) that receives its element, and `html.render` or `plainText.render` a call. The IR and the engines learned nothing. A renderer is a file of Fa, in the program, in a package or in `std`.

What a component receives can use the places of another one, so most of the work went to what may keep it. A first review found six ways to keep or to change such a place unseen: a function with a block body that creates an instance, a kept closure or a task that captures an element, a value moved after an element names it, a function given for a property that changes something, a local function that changes a local value, and a property that `requires` a value. Each has a program in [`components/`](../conformance/level-6/components/).

A second review tried about 200 programs. Its findings concern the local functions of a component: what one [changes through an event](../conformance/level-6/components/calls-of-local-functions.fa), what it [keeps in an element](../conformance/level-6/components/elements-of-local-functions.fa) or [gives to a task](../conformance/level-6/components/received-in-tasks.fa), [when it is declared](../conformance/level-6/components/names-of-functions.fa), and the [cleanup of a block](../conformance/level-6/components/cleanup.fa). Accepting more programs showed that native code read a freed text when a function [changed where its argument came from](../conformance/level-6/components/texts-given-to-events.fa): the caller now keeps this text. 2,250 random components give the same output on the three engines, or the same error.

A change of a private value of another file, or of what an event handler can reach, [needs no word](checker.md#effects) in the signature of a function with a block body.

### Items chosen with `if` and `for`

**Checkpoint** `b052a1ab5` · Rust formatting and Clippy passed · 1,045 tests passed

A list literal takes [`if` and `for`](../documentation/collections/arrays.md#items-chosen-with-if-and-for) among its items, for arrays, sets and maps. The checker [turns them into ordinary code](checker.md#524-arrays) that fills the list, so the IR and the engines learned nothing. 2,100 random lists give the output of a model written from the documentation, on the three engines.

A fresh review found no wrong result. It found that `fa format` could change its own output when a list ends a literal, inside the arguments of a call or beside a comment or a blank line, and that an item after a `return` could not be a spread.

### Reactivity of level 6 complete

**Checkpoint** `a7cfd8c35` · Rust formatting and Clippy passed · 1,036 tests passed

The [level 6 record](tasks/Implement%20language%20level%206.md) says where each part is described. `state`, `derived`, `watch`, subscriptions, `state` fields and cleanup functions run on the interpreter, on Bun and in native code, in the same order. Components are the other half of the level and are not started.

| Suite | Verified at this checkpoint |
| --- | --- |
| [Fa conformance](../conformance/README.md) | Level 6 adds 226 single-file programs and 8 projects. The accepted ones run on the interpreter, on Bun in both JavaScript styles and in native code, without and with optimization. 50 of them check errors at the expected line. |
| [IR conformance](../conformance/ir/level-6/) | The 53 new programs bring the total to 420. Each one also runs with a [runtime that finds leaks](native-code.md#7-the-runtime). |
| Generated programs | 15,573 random Fa programs about observers and 15,101 about local functions that use each other or are kept give the output of a model written from the documentation, on the three engines. |
| [Legacy review](../conformance/README.md#admitting-a-legacy-program) | 442 files left `legacy/`: the programs of this level cover them. The files about reactivity that stay there also need components, workers, locks, iterators or `OrderedColumnar`. |
| [Documentation](../documentation/advanced/reactivity.md) | The page describes the reactivity of the new compiler. The website passed type, snippet and article checks and built. |

Reviews, generated programs and the comparison of the engines found these defects. Each one has a program that fails without the correction.

| Area | Corrected |
| --- | --- |
| Tasks | A cancelled task destroys [what it would have moved later](../conformance/level-5/resources/moved-after-a-wait.foreign.fa). A reference and a derived value are lost [when a wait can change their place](../conformance/level-5/loans/held-across-waits-errors.fa). |
| Loans of observers | A block kept after a call is refused when [the part it follows can go away](../conformance/level-6/references/removed-parts-errors.fa), and accepted when [nothing removes it](../conformance/level-6/references/kept-parts.fa): a new item in a map or in a [growing collection](../conformance/level-6/references/growing-collections.fa) moves no other one. What a block [keeps elsewhere](../conformance/level-6/subscriptions/kept-by-blocks-errors.fa) counts too, and so does [a slice that a function returns](../conformance/level-6/references/returned-slices-errors.fa). |
| Loans of tasks | A block can't [change what a task uses](../conformance/level-6/watch/changes-what-a-task-uses-errors.fa). A task that receives a derived value [through another function](../conformance/level-6/derived/relayed-to-tasks-errors.fa) needs what this value reads, also through another derived value. |
| Places | A block can follow [a constant given to a function](../conformance/level-6/functions/constant-arguments.fa) and [a number around a local function](../conformance/level-6/functions/followed-numbers.fa), also an item or a field of a parameter, and [a named union that holds a collection](../conformance/level-6/functions/named-unions.fa). |
| Unknown functions | A function received as a parameter can [keep blocks in a list of its caller](../conformance/level-6/functions/unknown-functions.fa). |
| Local functions | A local function that another one uses was an opaque value there: a task could read a list [that it changes](../conformance/level-5/loans/captured-functions-errors.fa), and native code read freed memory. Each function now [builds the local functions that it uses](lowering.md#3-expressions) from their places, and calls them directly. A block that changes what it reads is refused [behind such calls](../conformance/level-6/watch/changes-through-local-functions-errors.fa) too. A local `async` function [counts what it captured](../conformance/level-6/functions/local-async-functions-errors.fa) at its waits, can [start itself](../conformance/level-5/start/started-by-local-functions.fa) and can receive [a derived value](../conformance/level-6/derived/given-to-tasks.fa). |
| Names of a place | After `use names = box.names`, a task or a block that uses the place by one name forbids [a change by the other](../conformance/level-5/loans/two-names-errors.fa), also when [each name is in another function](../conformance/level-6/functions/two-names-errors.fa). |
| Kept functions | A function or a lambda can't be kept when [the blocks of a function that it calls](../packages/checker/tests/cases/reactivity/kept-functions.fa) follow a number that ends before it. One that only reads the number [can be kept](../conformance/level-6/functions/kept-functions.fa). A function without captures that is given to a call [never ends](../conformance/level-6/functions/function-arguments.fa), so the blocks of the callee can use it later. |
| Missed runs | A derived value follows [a `state` field that its code reads by another name](../conformance/level-6/fields/of-the-module.fa). A block that prints [the length in an `IndexError`](../conformance/level-6/collections/signed-positions.fa) follows it. |
| Useless runs | A block follows [what a local function read](../conformance/level-6/functions/captured-functions.fa), and not all that it could read. It follows a length [only when its code uses it](../conformance/level-6/collections/signed-positions.fa), and only [the parts that a pattern names](../conformance/level-6/fields/patterns.fa). An assignment compares [the members of a named union](../conformance/level-6/watch/equal-members.fa) that holds no object, as a derived value [does too](../conformance/level-6/derived/equal-members.fa). |
| Views | A function that sees an object without its `state` fields receives [the place itself](../conformance/level-6/fields/views.fa), in an array, a [map](../conformance/level-6/fields/views-of-tables.fa), a [union](../conformance/level-6/fields/views-of-unions.fa) or a variadic parameter too. A field that all the members of a union have is followed [when one of them follows it](../conformance/level-6/fields/common-fields.fa). A parameter of another type works on a copy, so a call that waits is refused when [a block reads the original](../conformance/level-6/functions/converted-errors.fa), and one that changes the copy [when the change would be lost](../conformance/level-6/functions/converted-objects-errors.fa). [A function value](../conformance/level-6/functions/converted-functions-errors.fa) that changes its copy counts too. |
| Ends of values | A call that changes an argument can't end a value whose [cleanup function](../conformance/level-6/cleanup/lent-values-errors.fa) or [destructor](../conformance/level-3/destroy/lent-argument-errors.foreign.fa) reads this argument: native code read freed memory. A call never ends what it borrows: [a subscription in a variadic parameter](../conformance/level-6/subscriptions/given-to-functions.fa) stopped its block, and so did one inside an object that the call converts, which is [refused now](../conformance/level-3/destroy/converted-errors.foreign.fa). |
| Types that hold themselves | A block follows [an array of itself](../conformance/level-6/collections/recursive-arrays.fa) and a value whose function [receives its own type](../conformance/level-6/functions/recursive-types.fa). Copying the items of [such an array](../conformance/level-3/recursive/arrays.fa) no longer makes the compiler endless, and native code can take [a slice of it](../conformance/level-3/recursive/slices.fa). Such an array [can be optional](../conformance/level-3/recursive/optional-arrays.fa). An IR program and its text give the unions of [a recursive type](../conformance/ir/level-3/recursive-members.ir) the same order. |
| Internal errors | A function can change [an item that a reference selects in a slice](../conformance/level-3/references/items-of-slices.fa) and call `pop` on [an item of a captured array](../conformance/level-3/effects/captured-pops.fa). |
| Refused programs | The top level can give a value to an async call while [blocks only read it](../conformance/level-6/turns/values-given-by-the-top-level.fa), and [what it knows of this value](../packages/checker/tests/cases/reactivity/kept-blocks-at-the-top-level.fa) stays true after the wait. A block can follow [the value that an optional reference found](../conformance/level-6/references/optional-references.fa), such as `todos.get("a")`, while other code changes its parts, but not [the optional made for a call](../conformance/level-6/references/optional-references-errors.fa): native code read freed memory. |
| JavaScript | `clear` on an argument of a variadic parameter [empties the caller's collection](../conformance/level-3/effects/variadic-clear.fa), as in native code. |
| Module values | A function that uses a module value [by a path or by the name of a `use`](../conformance/level-3/effects/lent-by-another-name-errors.fa) counts, in [another file](../conformance/modules/level-3/lent-by-another-name-errors/) too, and a block that [changes what it reads by such a name](../conformance/level-6/watch/changes-by-another-name-errors.fa) is refused. A call that waits can't change [a copy of a module value](../conformance/level-5/loans/copies-of-module-values-errors.fa) that functions use, because the other tasks would read the old value. |
| Files | A block at the top of an imported file [can't change a module value](../conformance/modules/level-6/blocks-of-files-errors/). In a test file, [each test notifies the code shared with the others](../packages/driver/tests/tests.rs). |
| Cost | The loans of 160 groups of local functions with blocks take 0.23 s instead of 9.9 s. Those of [functions that go down a tree](../conformance/level-6/functions/recursive-values.fa) no longer make the compiler endless, and the time of functions that each use another one twice [no longer doubles](../packages/lowering/tests/lowering.rs) at each level. In a debug build, a chain of 200 derived values takes 0.4 s instead of 35 s, and 2 s instead of 18 s when a block of the same function reads each value. |

## 2026-12-28

### Level 5 complete

**Checkpoint** `cdb40b39d` · Rust formatting and Clippy passed · 1,007 tests passed · the optional parser stress test passed separately

The [level 5 record](tasks/Implement%20language%20level%205.md) says where each part is described. Async functions, `start`, `await`, cancellation, detached tasks, `Task.all`, `Task.any`, `Task.settled` and `sleep` of `std.time` run on the interpreter, on Bun and in native code, in the same order of turns.

| Suite | Verified at this checkpoint |
| --- | --- |
| [Fa conformance](../conformance/README.md) | Level 5 adds 316 single-file programs and 15 projects. The accepted ones run on the interpreter, on Bun in both JavaScript styles and in native code, without and with optimization. 81 of the files check errors at the expected line. |
| [IR conformance](../conformance/ir/level-5/) | The 78 new programs bring the total to 367. Each one also runs with a [runtime that finds leaks](native-code.md#7-the-runtime). |
| Generated programs | 1,000 random IR programs and 5,032 random Fa programs about tasks give the same output on the three engines, without a leak in native code. |
| [Legacy review](../conformance/README.md#admitting-a-legacy-program) | 291 files left `legacy/`: 147 moved to this level, and the others were merged into its programs or deleted. Of the async reproductions that stay there, 189 run and give the same result on the three engines. 3 exceed the time limit of the interpreter. |
| [Documentation](../documentation/advanced/concurrency.md) | The implementation notes describe the tasks of the new compiler. The website passed type, snippet and article checks and built. No internal link of the repository is missing its destination. |

Comparing the engines and reading the legacy cases found these defects. Those of the first four rows have a program that fails without the correction.

| Area | Corrected |
| --- | --- |
| Module values | One that other tasks can change is refused in the task that [an ordinary call returns](../conformance/level-5/loans/shared-calls-errors.fa), and behind [a reference that a function captured](../conformance/level-5/loans/captured-references-errors.fa). An unknown function can change [a value that no function names](../conformance/level-3/effects/unnamed-by-functions.fa). |
| Loans of tasks | A task keeps [the view that a function gives on to it](../conformance/level-5/loans/relayed-views.fa). |
| Errors | A function that can fail is refused where [a task would call it](../conformance/level-5/errors/failing-callbacks-errors.fa): nothing would receive its error. |
| IR | The validator refuses [a copied task at any depth](../packages/ir/tests/invalid/Ownership/copied-record-of-a-task.ir). |
| Engines | A cancelled task leaves its queue at once, and a task forgets the starters that have ended. A program that cancels a million sleepers keeps none of them. |

## 2026-12-27

### Optimized builds on every core

**Checkpoint** `058014a56` · Rust formatting and Clippy passed · 994 tests passed

An optimized native build has [one unit for each file](native-code.md#8-units), and the ThinLTO of LLVM copies the small functions between them. Before, one core optimized the whole program.

| `fa build --target=native` | Before | Now | | Memory |
| --- | ---: | ---: | ---: | ---: |
| Generic code, 122,000 lines | 101.7 s | 30.5 s | ×3.3 | 1,735 → 1,524 MB |
| Ordinary code, 159,000 lines | 38.5 s | 10.4 s | ×3.7 | 1,011 → 1,032 MB |
| Ordinary code, 24,000 lines | 4.9 s | 1.3 s | ×3.7 | 128 → 123 MB |
| Calculator, 305 lines | 0.11 s | 0.09 s | ×1.3 | 44 → 66 MB |

Six programs whose loops call small functions of another file show what the units cost. The time is that of the program:

| Program | One unit | Units |
| --- | ---: | ---: |
| Additions of vectors | 1.01 s | 1.00 s |
| Orders, with a generic function and a closure | 1.23 s | 1.16 s |
| Constants of another file | 0.98 s | 0.98 s |
| Words counted in a map | 0.55 s | 0.53 s |
| Recursion | 1.02 s | 0.97 s |
| Sieve of prime numbers | 0.96 s | 1.01 s |

Without the copies, the same vectors take 5 times longer. An executable is the same on 2 and on 8 threads. The one of the ordinary code grows from 4.4 to 4.6 MB.

### Clean builds in parts

**Checkpoint** `901fb6498` · Rust formatting and Clippy passed · 994 tests passed

The goal was to build large generic projects at least twice as fast. A clean build now [checks and lowers its files in parts](incremental-compilation.md#a-clean-build-in-parts), one for each core, with the records of the incremental builds. The IR is validated and the JavaScript is written on every core too. The checker copies less: the paths of a body [share their facts](checker.md#69-storage-and-cost), and each type is walked once.

Seconds on 8 cores, and memory at its peak. `c2046f0a9` is the reference of the goal.

| Program | Command | Before | Now | | Memory |
| --- | --- | ---: | ---: | ---: | ---: |
| Generic code, 122,000 lines | `fa check` | 6.17 | 1.56 | ×4.0 | 1,415 → 1,490 MB |
| | `fa run` on Bun | 7.69 | 2.66 | ×2.9 | 1,415 → 1,490 MB |
| | `fa run --target=native` | 9.31 | 4.44 | ×2.1 | 1,520 → 1,490 MB |
| | `fa build --target=native` | 104.6 | 101.7 | ×1.03 | 1,593 → 1,735 MB |
| Ordinary code, 159,000 lines | `fa check` | 1.68 | 0.72 | ×2.4 | 548 → 1,029 MB |
| | `fa run` on Bun | 2.20 | 1.08 | ×2.0 | 548 → 1,007 MB |
| | `fa run --target=native` | 2.77 | 1.69 | ×1.6 | 582 → 1,017 MB |
| | `fa build --target=native` | 39.6 | 38.5 | ×1.03 | 603 → 1,011 MB |

The processor cools for 8 seconds before each measure. When builds follow each other without a pause, it slows down more with every core at work: the native development build then gains ×1.9, and the other two gain the same.

Two costs remain:

- **Memory.** Each part holds its own types and declarations. This moves ordinary code away from the [goal of 512 MB](compiler-architecture.md#requirements-kept-for-later).
- **The optimized build** is still a single unit on one core. The [next entry](#optimized-builds-on-every-core) corrects it.

Less LLVM text does not make a development build faster. On the 4.2 million lines of the generic program, each of these was tried on the generated text before `llc`:

| Change of the text | Time of `llc` |
| --- | ---: |
| Every local in a register (`mem2reg`), an upper bound | −10 % |
| One copy function for the types that are copied alike | −7 % |
| Numbers in place of names for the values | −3 % |
| Short names of functions, fewer conversions, copies of one step written in place | No change |

What helped is on the side of Fa: [each unit is generated and compiled in one task](native-code.md#8-units), each name is written once, and the LLVM verifier runs in the tests only (−13 %). The next step would be to [generate fewer functions](tasks/Generate%20fewer%20native%20functions.md).

| Comparison with the last compiler | Result |
| --- | --- |
| 12,828 files, legacy programs included, in one part and in 16 | Same diagnostics and same IR |
| Random changes: 22,800 of projects of several files in 2 parts, 36,000 of generic programs in 16 parts, 28,800 of all the programs | Same diagnostics and same IR |
| [Every program and project of the conformance suite](../packages/driver/tests/recall.rs), alone, in parts and from both memories | Same diagnostics, IR and memory |

Random changes of projects found one defect of the parts before this checkpoint: a part that stopped at its first error did not ask for all the files that a single check loads.

### Generic callbacks in loops

**Checkpoint** `16cf60b25` · Rust formatting and Clippy passed · 991 tests passed

Random changes of the programs of the conformance suite, compared between two compilers, led to three defects of the checker. The first one accepted a wrong program.

| Program | Before | Now |
| --- | --- | --- |
| [A generic callback or local function in a loop](../packages/checker/tests/cases/generics/callbacks-in-loops.fa) that reads a local of the loop | Checked with the facts of the first pass only, so it could store 200 in an `Int8` | Checked again with the facts of each pass |
| [A recursive function](../packages/checker/tests/depth.rs) that passes itself a generic callback | Checked without end | `E-LIMIT-1` |
| [A body that asks for two new instances of itself](../packages/checker/tests/depth.rs) | Checked until memory ran out | `E-LIMIT-1` |

The new compiler gives the same diagnostics and the same IR as the last one on 12,826 files, legacy programs included.

### Generic code and aliases

**Checkpoint** `ea116ce97` · Rust formatting and Clippy passed · 990 tests passed

A comparison with the same programs in Rust found two costs that the programs of the [incremental builds](#incremental-builds) did not show, because they had neither generic code nor aliases.

| Cost | Measure | Before | Now |
| --- | --- | ---: | ---: |
| Each use of a generic type, each method call and each path walked a table of the whole program. | Check 120,000 lines of generic code | 33 s | 6.9 s |
| An [alias at the top of a file](incremental-compilation.md#processing-a-revision) passed a change on to every file that followed. | Check 159,000 lines of ordinary code again in a session, after a new signature | 1.1 s | 0.23 s |
| Both | The same edit in the generic code | 9.9 s | 0.36 s |

The new compiler gives the same diagnostics as the last one on 12,826 files, legacy programs included. 110 sequences of random edits on each project, and 700 on each of the seven that use aliases most, agree with a clean build. The [alias project](../conformance/modules/level-2/alias-chains/main.fa) joins the conformance suite.

An optimized native build is a single unit on one core. It takes 41 s for the ordinary code, where Rust takes 31 s with 16 units.

## 2026-12-26

### Incremental builds

**Checkpoint** `243595d35` · Rust formatting and Clippy passed · 989 tests passed

A [session](driver.md#sessions) keeps the last program of an entry and reuses [only function bodies](incremental-compilation.md#what-a-session-keeps). On 38,500 lines an edit takes 65 ms where a clean build takes 0.5 s. The [design](incremental-compilation.md#cost) gives the other measurements.

| Suite | Verified at this checkpoint |
| --- | --- |
| Random edits | 160 sequences of 24 edits on each project of the conformance suite, with three entries and both targets, agree with a clean build at every revision. The tests run 4 of them. |
| Conformance | Every program is checked again from its own memory and gives the same IR. |

The comparison with clean builds found defects on both sides.

| Area | Corrected |
| --- | --- |
| Checker | A default of the wrong type that needs itself through another file was an internal error. It is [reported like any other](../conformance/modules/level-2/mistyped-default/). |
| Clean builds | Finding a declaration read the whole table of the program, and so did each function that infers its result. A clean build of 192,000 lines went from 5 s to 2.5 s. |
| Files loaded in advance | Reading the files of the last build before discovering them showed other syntax errors than a clean build. A session now discovers files like a clean build. |

### Level 4 complete

**Checkpoint** `634aedfbd` · Rust formatting and Clippy passed · 973 tests passed · the optional parser stress test passed separately · all six task tests passed

The [level 4 record](tasks/Implement%20language%20level%204.md) groups the work by feature. The [native engine](native-code.md) reads the same IR as the interpreter and the JavaScript generator, and runs every program that they run. `fa run`, `fa build` and `fa test` accept `--target=native`.

| Suite | Verified at this checkpoint |
| --- | --- |
| [Fa conformance](../conformance/README.md) | Levels 0 to 3 hold 1,168 single-file programs and 55 projects. The accepted ones run on the interpreter, on Bun in both JavaScript styles and in native code, without and with optimization. 15 of them hold [for Bun only](../conformance/README.md#expectations) and 5 for native code only. This level adds 23 programs. |
| [IR conformance](../conformance/ir/) | The 44 new programs bring the total to 287. One holds for JavaScript numbers only. Each of the others also runs with a [runtime that finds leaks](native-code.md#7-the-runtime). |
| Generated programs | 22,499 accepted programs of the [level 3 generators](#level-3-complete) give the same output and status on the interpreter and in native code. They cover references and effects, resources and destruction, and map entries. 3,204 random IR programs also agree on the interpreter, on JavaScript and in native code, without and with optimization. Other generators compared numbers, strings, arrays and tables. |
| [Legacy review](../conformance/README.md#admitting-a-legacy-program) | 1,320 of the 5,014 files compile for the native target, and 1,314 give the same result as the interpreter. The other 6 exceed the time, stack or memory limit of the interpreter. |
| [Documentation](native-code.md) | The implementation notes describe the native target. The website passed type, snippet and article checks and built. No internal link of the repository is missing its destination. |

Comparing three engines found defects in each part of the compiler. Each one has a program that fails without its correction.

| Area | Corrected |
| --- | --- |
| Native code | An object parameter that receives another value [stays out of its caller](../conformance/ir/level-0/parameters-are-copies.ir). A union can have [more than 256 members](../conformance/level-1/named-unions/more-members-than-a-byte-counts.fa). Joining strings no longer counts them again. |
| JavaScript | [Recursive values](../conformance/ir/level-3/) are compared by the types of both sides. A borrowed place with narrower numbers is [read with the types of the function](../conformance/level-3/references/wider-numbers.fa), and the data of a member is [lent without its tag](../conformance/level-3/references/member-data.fa). The keys `5` and `5n` of [`Integer \| Int64`](../conformance/level-2/tables/two-integer-kinds.fa) are equal. |
| IR | An array has [one of three storages](native-code.md#growing-arrays). An [array call on a view](intermediate-representation.md) is refused. The page states what the engines rely on during a call. |
| Checker | A loop can [write the items of the view](../conformance/level-3/references/view-iteration.fa) that it iterates over. A `reuse` of [the reference that a loop reads through](../conformance/level-3/references/reuse-beside-loop.fa) is refused, and so is [a write through another field order](../conformance/level-3/effects/another-layout-refused.fa). A lambda cannot reach a place [both directly and through a requirement](../conformance/level-3/requirements/callback-overlap.fa) that it changes. An alias can come [before the recursive type that holds it](../conformance/level-3/recursive/aliases.fa). |

An optimized native build can turn a recursion into a loop, which [never overflows the stack](native-code.md#6-stops-and-limits).

## 2026-12-25

### Level 3 complete

**Checkpoint** `64a1634b9` · Rust formatting and Clippy passed · 908 tests passed · 297 passed in release mode across the six compiler components · the optional parser stress test passed separately

The [level 3 record](tasks/Implement%20language%20level%203.md) groups the completed work by feature. The [cleanup project](../conformance/modules/level-3/cleanup/main.fa) starts two resources in dependency order, replaces one from another file and closes the rest at the end of the program, through `fa compiler interpret`, `fa run` and the output of `fa build` on Bun.

| Suite | Verified at this checkpoint |
| --- | --- |
| [Fa conformance](../conformance/README.md) | Level 3 adds 342 single-file programs and 7 projects. Of these, 302 run on the interpreter and both JavaScript styles on Bun. The other 47 check errors at the expected file and line. Every accepted program gives the same output with overflow checks disabled. |
| [IR conformance](../conformance/ir/level-3/) | The 26 new programs bring the total to 243. |
| Generated programs | 22,359 accepted programs printed what a Python model of the same program prints, on the interpreter and on Bun. They cover references and effects, resources and destruction, and map entries. |
| [Documentation](tasks/Review%20level%203%20diagnostics%20and%20implementation%20notes.md) | The website passed type, snippet and article checks and built. No internal link of the repository is missing its destination. |
| [Legacy review](../conformance/README.md#admitting-a-legacy-program) | `fa check` completed on all 5,014 files and accepted 1,139. The interpreter and `fa run` agree on 1,133. The other 6 exceed the time, stack or memory limit of one engine. |

Two audits and the generated programs looked for wrong answers after the features were complete. Each defect has a case that fails without its correction.

| Area | Corrected |
| --- | --- |
| Operands held by an operation | A [module value](../conformance/level-3/references/held-receivers.foreign.fa) assigned by a later argument, and the map of an assignment while its key runs, are refused. A spread copies its fields where it is written. |
| Places selected by a call | A method can change [the entry or the reference](../conformance/level-3/references/selected-receivers.fa) that a call returns. An operation that holds a map entry accepts [a write of another key](../conformance/level-3/references/held-entries.fa). |
| Local functions | They bind their arguments and [defaults](../conformance/level-3/references/structure-defaults.fa) like functions of a file. Each instance of a generic one reads the current captures. |
| Callbacks | A built-in method checks its callback like any call. A function that [only stores its callback](../conformance/level-3/effects/registered-handlers.fa) does not run it. |
| Copies | `copy` to [another representation](../conformance/level-3/moves/converted-collections.fa) leaves its source usable. |
| Termination | The check of a loop that calls a function with an error always ends. |

The programs that remain refused although they are safe are in [a separate task](tasks/Accept%20more%20safe%20references%20and%20effects.md), each with the form to write today.

[Level 4](tasks/Implement%20language%20level%204.md) can start with native code from the same IR. The CLI target remains Bun.

### Level 3 ownership and local references

**Verification** · Rust formatting and Clippy passed · 902 workspace tests passed · the optional parser stress test passed separately · 292 tests passed in release mode across the six compiler components · all six task tests passed

The [IR task](tasks/Represent%20ownership%20and%20cleanup%20in%20the%20IR.md) is complete. A function signature records which arguments it owns. The body records copies, moves, borrows and destruction. The validator follows consumed values across branches, loop back edges and error handlers. [Eight hand-written programs](../conformance/ir/level-3/) exercise these instructions on the interpreter and both JavaScript styles, including [cleanup after a failed call](../conformance/ir/level-3/cleanup-paths.ir).

The [checker](checker.md#8-level-3) and [lowering](lowering.md#local-references) now handle explicit `copy`, local `use`, patterns, `mutable use` and `reuse` along a fixed owner path. A [typed lookup](../conformance/level-3/references/typed-lookup.fa) keeps the original location. [Nested indices](../conformance/level-3/references/known-indices.fa) keep the value selected at each step. A [generic function in another file](../conformance/modules/level-3/copy/main.fa) returns a copy that the caller can change independently. A [search across files](../conformance/modules/level-3/search/main.fa) uses an imported predicate and propagates a callback failure to the caller.

| Check | Result |
| --- | --- |
| [Conformance](../conformance/README.md) | The 834 single-file cases and 50 projects include 35 new level 3 cases. All 745 accepted programs agreed on output, errors and exit status under `fa compiler interpret`, `fa run` and the Bun output of `fa build --overflow-checks=true`. The 34 accepted level 3 programs also agreed with default build settings. |
| [Index checks](../packages/driver/tests/generated_facts.rs) | Both target layouts classify 880 removals correctly. In 320 cases the original element remains accessible. The other 560 report `REF001` at the read. |
| [Robustness](../packages/checker/tests/robustness.rs) | The historical corpus passed. The chain of 1,500 functions returns `E-LIMIT-1` on the standard stack and with 7,200 KiB. |
| [Documentation](../documentation/collections/arrays.md#common-methods) | Eight examples checked with `fa`. The website passed type, snippet and article checks and built with no unresolved internal links. |

The remaining collection operations, borrowed parameters, owner paths across calls, automatic moves and cleanup follow in [the rest of the level](tasks/Implement%20language%20level%203.md).

### Explicit module paths

**Verification** · Rust formatting and Clippy passed · 896 tests passed · the optional parser stress test passed separately · all six task tests passed

The [migration](tasks/Require%20explicit%20module%20paths.md) applies the [lookup decision](decisions.md#make-references-between-modules-explicit) before level 3. A bare name resolves in the file or the prelude. Each path selects one namespace. [Module aliases](../conformance/modules/level-2/explicit-paths/) share the original value and its access rights.

| Check | Result |
| --- | --- |
| [Conformance](../conformance/README.md#programs-with-several-files) | `fa check` matched the expected diagnostics in 801 single-file cases and 48 projects. All 711 accepted programs agreed on output, errors and exit status under `fa compiler interpret`, `fa run` and the Bun output of `fa build --overflow-checks=true`. |
| [Release settings](driver.md#arithmetic-overflow) | With overflow checks disabled, the 166 accepted level 2 programs also matched the default output of `fa build`. |
| [Clean builds](incremental-compilation.md#clean-build-comparisons) | 26 revisions on both target layouts. Deleting `tools/count.fa` produces `E-DECL-1` at `folder.count`. Restoring it recovers `5 11`. A [root reference](../packages/cli/tests/command/module_paths.rs) keeps its original target across both edits. |
| [Documentation](../packages/cli/tests/command/guides.rs) | Both introductory projects run. The website passed type, snippet and article checks and built successfully. |

## 2026-12-24

### Incremental compilation design before level 3

**Compiler baseline** `908206cb0` · Rust formatting and Clippy passed · 880 tests passed · the optional parser stress test passed separately · all six task tests passed

The [design](incremental-compilation.md) separates declaration identity from file revisions and records which callers depend on a contract, a body or a source location. [Level 3](tasks/Implement%20language%20level%203.md) can start with ownership in the IR and borrowed references. [Level 4](tasks/Implement%20language%20level%204.md) adds independent native units. The [first cache](tasks/Reuse%20compilation%20results%20across%20edits.md) follows level 4.

The driver compiled 26 revisions across [seven projects](incremental-compilation.md#clean-build-comparisons) from scratch on both target layouts. The interpreter ran the accepted programs on both layouts. For the JavaScript layout, both styles on Bun, `fa run` and `fa compiler interpret` matched the driver. Tightening a predicate made the same call fail with `E-CONTRACT-1`. Undoing the edit restored the output `3`.

## 2026-12-22

### Level 2 complete

**Checkpoint** `6906fe8a5` · Rust formatting and Clippy passed · 880 tests passed · the optional parser stress test passed separately

The [level 2 record](tasks/Implement%20language%20level%202.md) groups the completed work by feature. The [scoreboard](../conformance/modules/level-2/scoreboard/main.fa) prints the same winner and loads its scores once through `fa compiler interpret`, `fa run` and the output of `fa build` on Bun.

| Suite | Verified at this checkpoint |
| --- | --- |
| [Fa conformance](../conformance/README.md) | Level 2 adds 138 single-file programs and 45 projects. Of these, 165 run on the interpreter and both JavaScript styles on Bun. The other 18 check errors at the expected file and line. Levels 0 and 1 retain 71 and 591 cases. |
| [CLI](driver.md#project-compilation) | The CLI checked all 183 cases in place with their neighboring files present. `fa run` and the output of `fa build` matched the interpreter. All 255 Fa files in the new cases pass `fa format --check`. |
| [IR conformance](../conformance/ir/) | The 8 new programs bring the total to 217. The [driver](../packages/driver/tests/conformance.rs) also checks the IR text round trip for accepted projects on both target layouts. |
| [Documentation](tasks/Review%20level%202%20diagnostics%20and%20implementation%20notes.md) | The two [introductory projects](../packages/cli/tests/command/guides.rs) build and run. The website passed type, snippet and article checks. Its 79 pages have 6,168 internal links with no missing destinations. |
| [Legacy review](../conformance/README.md#admitting-a-legacy-program) | `fa check` completed on all 5,030 remaining files. The 945 accepted inputs produced IR and completed a build or test run. The other 4,085 reported errors. These files remain outside the conformance counts. |

A separate run with [overflow checks](driver.md#arithmetic-overflow) disabled compared both JavaScript styles with the interpreter. All three agreed. The [field default](../conformance/modules/level-2/field-location) and [parameter default](../conformance/modules/level-2/parameter-location) then print `9007199254740992`. With checks enabled they stop at the line that defines the default.

The interpreter and `fa run` agreed on output, errors and exit status for all 429 legacy examples compared. Of those, 416 matched their historical output. Ten expect different string or number formatting and three assume native capacity for [arrays](../documentation/collections/arrays.md#capacity-and-reservation) or [strings](../documentation/values/strings.md#capacity-and-reservation).

The level 1 fixtures dropped four `E-LEVEL-1` expectations when [comparators](../conformance/level-1/array-methods/order-refusals.fa), [stored parsers](../conformance/level-1/enumerations/member-operation-errors.fa) and [destructuring](../conformance/level-1/when/binding-errors.fa) became available. The Fa code in those cases is unchanged. All 662 cases from levels 0 and 1 give the same diagnostics in isolation and with their neighboring files present.

| Final checks | Result |
| --- | --- |
| Name lookup | Running the examples in place exposed seven accidental imports. [Local names and aliases](tasks/Resolve%20namespace%20members%20and%20aliases.md) now take precedence over other scripts and neighboring programs. This also let 16 more legacy examples compile. |
| Diagnostics | The checker reports [inference cycles across files](../conformance/modules/level-2/inferred-callback-cycle) and identifies [destructors](tasks/Run%20destructors%20on%20each%20scope%20exit.md) as level 3. The driver fails the build if the checker produces neither a program nor an error. |
| Calls | A method preserves [both integer kinds](../conformance/level-2/methods/integer-alternatives.fa). Direct and stored [console calls](../conformance/level-2/console-spreads.fa) expand collections in order and [check earlier arguments](../packages/checker/tests/cases/function_values/console.fa) even when a later argument never returns. |
| Test discovery | The [test harness](../packages/conformance/src/lib.rs) reports unreadable files and directories. All six [task tests](../scripts/tests/) pass. |

[Level 3](tasks/Implement%20language%20level%203.md) can start with the IR representation of ownership and the resolution of reference paths. The CLI target remains Bun. Native execution belongs to [level 4](tasks/Implement%20language%20level%204.md).

### Generic applications and type differences

**Checkpoint** `86c25ce86` · Rust formatting and Clippy passed · 868 tests passed · one optional parser stress test

- [Generic functions](tasks/Check%20generic%20declarations%20and%20applications.md) keep their unbound parameters through [partial application](../conformance/level-2/generics/remaining-arguments.fa) and [composition](../conformance/level-2/generics/middleware.fa). Expected function types guide literal arguments.
- [Type differences](../conformance/level-2/type-difference) resolve in the checker. A split integer range retains its storage width, and a remaining member of a named union retains its declaration.
- The [generic examples](../documentation/types/generics.md) and [type functions](../documentation/types/type-functions.md) run independently. The examples marked as errors demonstrate the intended refusals.

### Project configuration, entry points and generic arguments

**Checkpoint** `b56de2d67` · Rust formatting and Clippy passed · 865 tests passed · one optional parser stress test

- [Generic arguments](../conformance/level-2/generics) include exact composite values and `Void` in result positions. Empty parameterized ranges become `Never`. The checker also validates independent bounds and defaults of an unused declaration.
- [Literal types](../conformance/level-2/literal-types) distinguish Boolean and floating-point values in alternatives, fields and patterns. Assigning a new value clears the corresponding proof.
- After this checkpoint, `0cd223c18` kept the [file of a default expression](../conformance/modules/level-2/nested-field-location) in runtime diagnostics. `467c42d4a` shared [module pattern bindings](../conformance/modules/level-2/pattern-values) across functions. `984047cab` and `bbb7902bd` completed the [configuration inheritance checks](tasks/Run%20packages%2C%20scripts%20and%20tests.md).

### Namespace lookup and generic calls

**Checkpoint** `e483097bb` · Rust formatting and Clippy passed · 852 tests passed · one optional parser stress test

- [Generic calls](../conformance/level-2/generics) infer arguments from the call, the expected result and the payload of a union member. Unused bodies are checked with symbolic parameters. A [regression case](../conformance/level-2/generics/live-captures.fa) covers a local generic function inside a loop.
- [Project commands](../packages/cli/tests/command.rs) check configuration files, select libraries and keep workspace build destinations separate.
- After this checkpoint, `03592f838` completed [namespace aliases](tasks/Resolve%20namespace%20members%20and%20aliases.md), including a block alias that hides an outer parameter.

### Files, methods and callable values

**Checkpoint** `5f1b6fca5` · Rust formatting and Clippy passed · 846 tests passed · one optional parser stress test

- [Files](tasks/Resolve%20declarations%20across%20Fa%20files.md) keep their own scopes and source locations. The [command tests](../packages/cli/tests/command.rs) exercise package selection, workspace defaults, scripts and tests with neighbouring files.
- [Methods](tasks/Call%20methods%20defined%20by%20the%20user.md) resolve on the actual receiver. [Partial application and composition](tasks/Compose%20and%20partially%20apply%20functions.md) preserve contracts and evaluation order.
- The first [generic examples](../conformance/level-2/generics) in `ba3c74110` run on all three execution paths. Inference and declaration checks remain in progress.

### Shared values and calls

**Checkpoint** `7ec4a6741` · Rust formatting and Clippy passed · 820 tests passed · one optional parser stress test

- [Patterns](tasks/Destructure%20values%20and%20patterns.md) now cover parameters and loops. [Maps and sets](tasks/Implement%20maps%20and%20sets.md) share their key comparison across the interpreter and both JavaScript outputs.
- [Stored functions](tasks/Store%20and%20call%20functions%20and%20closures.md) carry their contracts. [Collection calls](tasks/Call%20functions%20from%20collection%20operations.md) cover callbacks, stable sorting and partial updates when deletion fails.
- [Module initialization](tasks/Initialize%20module%20values%20in%20dependency%20order.md) follows the checked calls, including a default only when used. `4b7662383` covers the [entry rules](../packages/checker/tests/modules.rs), including arguments, returned status and errors. The targeted checks and conformance programs pass on this later work.

### File boundaries

`388578e01` gives each file a separate token stream and syntax root. [Tests of source positions](../packages/parser/src/tests/source_map.rs) cover an empty file, an unclosed token, UTF-8 columns and a trailing comment in the preceding file. All 410 active parser tests and Clippy passed.

The first [level 2 example](tasks/Resolve%20declarations%20across%20Fa%20files.md) moves a predicate and its caller into separate files.

## 2026-12-21

### Level 1 complete

**Checkpoint** `c6ef092b6` · Rust formatting and Clippy passed · 814 tests passed · the parser stress test passed separately

The [level 1 record](tasks/Implement%20language%20level%201.md) groups the completed work by feature. The [report example](../conformance/level-1/field-facts/report.fa) produces the same output through `fa compiler interpret`, `fa run` and the file emitted by `fa build` on Bun. Three standalone tests also produced the same results by file, by discovery and through the interpreter.

| Suite | Verified at this checkpoint |
| --- | --- |
| [Fa conformance](../conformance/README.md) | 71 level 0 and 591 level 1 programs. The checker verifies expected diagnostics. Executable programs run on the interpreter and in both JavaScript styles on Bun. |
| [IR conformance](../conformance/ir/) | 66 level 0 and 143 level 1 programs exercise the engines without the checker or lowering. |
| [Documentation](tasks/Review%20the%20level%201%20implementation%20notes.md) | The website passes type checks, snippets, article checks and the production build. |
| [Legacy review](../conformance/README.md#admitting-a-legacy-program) | `fa check` completed on all 5,037 remaining files without a crash or timeout. No diagnostic identified a level 1 construct as future work. These files retain their original harnesses and remain outside the conformance counts. |

A separate [release arithmetic](driver.md#arithmetic-overflow) check compared both JavaScript outputs with the interpreter. All three agreed. Five loops whose only exit was overflow used bounded variants for that comparison. The normal conformance suite ran the original programs. Rechecking with native integer bounds changed some expected diagnostics, as in [wide conversions](../conformance/level-1/integers/wide-conversions.fa). Native execution belongs to [level 4](tasks/Implement%20language%20level%204.md).

The last changes closed the following gaps.

| Area | Evidence |
| --- | --- |
| [Bytes and UTF-8](tasks/Implement%20Bytes%20and%20UTF-8%20conversion.md) | Strict decoding identifies the first invalid byte. The lossy path preserves the rest of the text. |
| [Numeric alternatives](tasks/Check%20integer%20literal%20types%20and%20disjoint%20ranges.md) and [literal tests](tasks/Check%20literal%20members%20and%20pattern%20bindings.md) | A test distinguishes representations in a mixed union. A short-circuit condition keeps the proof about the payload on the branch that tested it. |
| [Errors](tasks/Define%20Error%20and%20the%20built-in%20error%20types.md) | A result cannot include a direct error alternative. The position of `try` depends on which part of the assignment can fail. |
| [Fields and tuple positions](tasks/Narrow%20local%20field%20paths.md) | A write discards proofs about the replaced place. Changing the length of an array inside an optional preserves its presence. |

[Level 2](tasks/Implement%20language%20level%202.md) is ready. The first proposed check moves a predicate across a file boundary and proves its precondition at the call site.

### Enumeration subsets, collections and string operations

**Checkpoint** `af295ae41` · Rust formatting and Clippy passed · 812 tests passed · one parser stress test ignored by default

| Change | Evidence |
| --- | --- |
| [Constant expressions](tasks/Use%20constant%20integer%20bounds%20and%20tuple%20positions.md) | Tuple reads and writes use the same positions. Target bounds determine integer constants. |
| [Enumeration members](tasks/Enumerate%20and%20parse%20enumeration%20members.md) | The declaration still identifies a member in a wider union. |
| [Array ordering and sums](tasks/Order%20and%20sum%20arrays%20without%20callbacks.md) | Mixed integer representations reach the right element. Sorting a copy preserves its source. |
| [Growing arrays](tasks/Implement%20growing%20arrays.md) | An empty fallback gets its destination storage. Changing the storage of a typed array requires a constructor. |
| [Strings](tasks/Transform%20UTF-16%20strings.md) | Positions count code units. Character iteration and grapheme splitting have separate tests. |

After the checkpoint, `6481d5f4d`, `0c0f669ce` and `68fb8ab8e` completed the order operations, growing arrays and member subsets. `70fe4d443` separates invalid expressions from the features of later levels.

### Unions, pattern bindings and searches

**Checkpoint** `c9009fb60` · Rust formatting and Clippy passed · 810 tests passed · one parser stress test ignored by default

| Change | Evidence |
| --- | --- |
| [Literal members and bindings](tasks/Check%20literal%20members%20and%20pattern%20bindings.md) | A bound value carries the matched interval. Two members with the same literal remain distinct. |
| [Constructors and searches](tasks/Construct%20and%20search%20arrays%20and%20strings.md) | Array membership uses item equality. String methods report positions in UTF-16 units. |
| [Object alternatives](tasks/Distinguish%20anonymous%20object%20alternatives.md) | A tag survives a [join](../conformance/level-1/unions/joined-objects.fa) and a [comparison](../conformance/level-1/unions/comparing-records.fa) even inside an array. |
| [Integer alternatives](tasks/Check%20integer%20literal%20types%20and%20disjoint%20ranges.md) | The same value in `Integer` and `Int64` compares equal. A type test distinguishes their storage. |

After the checkpoint, `616c4cb9e` through `d72e14168` cover saved discriminants, inferred joins, mixed integer storage and partial range proofs. The checker, lowering examples and source conformance passed on the integrated tree.

### Numbers, contract proofs and evaluation order

**Checkpoint** `a672e9360` · Rust formatting and Clippy passed · 807 tests passed · one parser stress test ignored by default

| Commits | Integrated behavior |
| --- | --- |
| `fbf03531e` | [Inline arrays](tasks/Implement%20inline%20arrays.md) keep a fixed capacity and expose only initialized items. |
| `d81e1d6c1`, `30d0d6730`, `7a9879824`, `0a3dcaa72` | `BigInt` stays exact beyond 128 bits. Percentages retain their type. Wide flags keep their own operations. |
| `bca4617a7` | [An operand that leaves](../conformance/level-1/never/operands.fa) keeps the prefix of the expression and skips the rest. |
| `c53f92e0a`, `1c39eb07c`, `3a517466f` | Extrema preserve signed zero and NaN. Explicit integer policies apply in every build. |
| `69b23d348`, `da355da89`, `16f6e269f`, `a672e9360` | [Decimal parsing](../conformance/level-1/parsing/) reports typed errors. The receiver determines the width of each shift. |
| `40dea1f9f` | Source formatting leaves generated JavaScript under the golden tests' control. |

After this checkpoint, `3bd8acbf0` and `379ae2644` connected the [contracts page](../documentation/functions/contracts.md) to [a checked example](../packages/lowering/tests/programs/position.ir) and its missing-bound diagnostic. The site checks and build passed. The mixed numeric program in `ab7a6dc32` passed conformance. The separate parser stress test passed with the revised documentation.

### Collections, direct calls and overflow policies

**Checkpoint** `ccb66e231` · Rust formatting and Clippy passed · 802 tests passed · one parser stress test ignored

| Commits | Integrated behavior |
| --- | --- |
| `744935e39`, `c41c04eca`, `a02516efb` | [String operations](checker.md#524-arrays) use UTF-16 indices, visit code points and preserve cut surrogate pairs. Array slices copy their initialized items. |
| `4897af287`, `bcba59a0a` | Array methods update bounds on success. A write cannot invalidate an earlier selection. [A change inside an optional](../conformance/level-1/arrays/optional-changes.fa) preserves the union alternative. |
| `cd636fbad`, `ccb66e231` | `is in` tests subsets of flags and looks for equal array elements. A literal list can narrow a string. |
| `4b409662f`, `ec379aba7` | The [driver](driver.md) selects the overflow policy. Explicit float conversions check the destination after rounding. |
| `81767b5ef` | [Direct calls](../conformance/level-1/calls/order.fa) evaluate named arguments in source order, then defaults and preconditions. |

The full run exposed a nonterminating check of a legacy program that changes an optional array. The checker had recorded a length as a union position. The run above includes the correction and regression case.

### Signed indices and optional reads

`ee4e0f1f4` adds [checked indices](checker.md#524-arrays) to reads and assignments. A failed write of `grid[i][j]` stops before its right operand. The original signed index and the length reach the handler. A receiver replaced by the index retained its old contents for the read, which level 3 [refuses](checker.md#25-reference-rules). A known miss through `get` revealed a constant `none` entering the present branch of `??`. Lowering now emits the fallback directly in that case.

### Integration and language features

**Checkpoint** `075a3e3d4` · Rust formatting and Clippy passed · 791 tests passed · one parser stress test ignored

| Commits | Integrated behavior |
| --- | --- |
| `9eced2176`, `fe3d40e3c`, `37142b37c` | [Array writes](checker.md#524-arrays), [handlers](checker.md#525-errors) and [numeric members](checker.md#526-built-in-members) share the checked destination. The first combined run passed 776 tests. |
| `1c51153d2`, `11201ef34` | Array operations and UTF-16 strings share length and slice operations in the IR. The combined run passed 777 tests. |
| `d29c3d5d5`, `b0afbed67` | `while let` binds a present value for one round. `for` binds the item of a mutable array to its place. |
| `aaf7e18af`, `db48a43a2` | [Built-in errors](checker.md#525-errors) carry ordinary data. Unknown divisors, exponents and integer conversions can fail through `try` and `catch`. |
| `7be66033e`, `abc60773c` | [Explicit 64-bit and 128-bit integers](tasks/Support%20exact%2064-bit%20and%20128-bit%20integers.md) stay exact in JavaScript, including through aggregate stores. |
| `a1e7e238c` | [Standalone tests](tasks/Run%20test%20blocks%20with%20fa%20test.md) share assertion diagnostics and isolated test bodies across engines. |
| `9146afd0b`, `78ec08451` | [Stored ranges](tasks/Support%20Range%20values.md) support iteration, membership and open endpoints. |
| `081bacf5f`, `075a3e3d4` | Restored the proof suggested by the arithmetic diagnostic and reduced the size of compiler data structures. |

### Integration review

The last commit on `main` was `a8acd0c91`. The index matched the complete integration of `9d022d915` (18b2) on that commit. It added proven array writes, negative indices and inference for empty arrays. The [contracts draft](tasks/Reconcile%20the%20contracts%20documentation%20with%20the%20checker.md) was outside the index.

| Tree checked | Result |
| --- | --- |
| Local workspace including 18b2 | `just test` passed 775 tests, with one ignored parser stress test. Rust formatting and Clippy passed. |
| Local conformance corpus | 71 level 0 and 369 level 1 Fa programs, including expected diagnostics. The independent IR corpus contained 66 and 98 programs respectively. |
| Website with the contracts draft | Type checks, snippets, articles and static build passed. The repository formatter flagged [58 JavaScript fixtures](tasks/Keep%20JavaScript%20output%20fixtures%20out%20of%20source%20formatting.md). |
| Four other branches in isolation | Checker cases and driver conformance passed for 15b2 and 6c3. IR, interpreter and JavaScript tests passed for 20a and 22a. The combined tree had yet to be tested. |

**Integration risks.** A trial merge of `catch` with 18b2 conflicted in `packages/lowering/src/lib.rs`. Both change how expressions write to a destination. The numeric member work also touched this path. Array operations and UTF-16 strings overlapped in the IR design, interpreter and JavaScript output. The [integration notes](tasks/Implement%20language%20level%201.md#implementation-by-feature) identify the commits and the cases to check.

**Contract example.** The single-file `isPosition` example from the draft compiled to one predicate call and a plain indexed read. Both engines returned `23` at index 0 and `none` at index 1 for `[23]`. Removing the upper bound produced `E-CONTRACT-1` at the call. This establishes the single-file case only.

## 2026-12-20

### Array reads, Float32 and typed failures

These four commits followed the 772-test checkpoint at `e971f59be`.

| Commit | Change | Observable behavior |
| --- | --- | --- |
| `717e9857b` | [Arrays in the checker and lowering](checker.md#524-arrays) | Literals, equality, printing, length and proven reads reach both engines. An unknown bound still gets `E-LEVEL-1`. |
| `2b2a1fd73` | [JavaScript presentation](javascript-output.md#4-presentation) | Optional chains, Boolean tests, constants and unused error bindings produce simpler output while preserving evaluation order. |
| `5e03c3501` | [Float32](intermediate-representation.md#float32) | Each operation rounds to its destination width. Printing uses the shortest decimal that reads back at that width. |
| `a8acd0c91` | [Typed errors](checker.md#525-errors) | Fa accepts `Errors`, `throws`, `throw` and `try`. The IR already handles failures. Source handlers were still on a separate branch. |

### Unions, errors and arrays in the engines

**Checkpoint** `e971f59be` · 772 tests passed

- [Unions](checker.md#520-unions) support distinct kinds and string literal types. Named alternatives carry tags and optional data. A binding with `as` uses the ordinary narrowing rules. Enumerations use their declared integer values for coverage.
- [Safe access](checker.md#521-safe-access) evaluates the receiver once. Spreads and `.=` use ordinary field operations. Float floor division and remainder derive the quotient from the remainder. Conformance uses exact powers because platforms may round a power differently.
- [Failures](intermediate-representation.md#34-failures) leave a block through `throw` and reach the nearest handler. A failure leaving the entry prints `error: ` and its text, then exits with status 1. A JavaScript constructor used before its class declaration failed under Node after passing on Bun. A function declaration fixed the ordering.
- [Array items](intermediate-representation.md#arrays) use proven index steps. A store copies the value. Engines can share storage while no mutation exposes it. Explicit ownership rules belong to level 3.

### Objects, tuples and patterns

| Checkpoint | Capability | Tests passed |
| --- | --- | ---: |
| `703bbd8c4` | `when`, object literals and fields, optional clauses, tuples in the engines | 746 |
| `69b6b86ca` | Structural object types, field defaults, `readonly`, tuple syntax, `is` patterns and unions in the IR | 753 |

A [pattern](checker.md#517-when) builds the same test for `is` and `when`. A match tracks coverage separately, so a missing case names an uncovered value. A tuple reuses a record with positional fields.

[Structural stores](intermediate-representation.md#structural-records) project the destination fields. An argument can retain a wider layout. A review exposed a JavaScript fold that lost a copy when a literal contained a shared record. The fix in `8ab5ec694` pushed copies down to the nested records. Tests exercise mutations after copying.

### Loops, arithmetic and optionals

| Checkpoint | What changed | Tests passed |
| --- | --- | ---: |
| `50d8e506e` | A range loop uses an immutable integer counter with bounds in the facts. An inclusive loop exits before incrementing its final value. | 728 |
| `6a808a64e` | Integer division, remainder and power accept proven operands. A `do` block or a `loop` can produce a value. | 734 |
| `a0fe8264a` | The engines gained binary64 arithmetic. Calls returning `Never` end a path. | 735 |
| `18ff6635e` | Float syntax reached the checker. The engines represented an optional as its value or `none`. | 736 |
| `bdc294ae9` | Optional narrowing and `??` reached the checker. Records gained field paths, equality, printing and copy semantics. | 739 |

- **Evaluation order.** A later call cannot establish a divisor proof for an earlier operation. A comparison chain may stop at any link. A `continue` in a range loop must advance its counter. The [lowering rules](lowering.md#3-expressions) keep these decisions common to both engines.
- **Arithmetic limits.** Exact remainder analysis for a wide divisor range once took 3.5 seconds. After 64 quotients the checker uses a conservative bound. A potentially overflowing result retains only its type range so a proof also holds in a wrapping build.
- **Printing.** Rust and JavaScript can choose different shortest decimals at a tie. The [binary64 printer](intermediate-representation.md#binary64) matched Bun on 69,000 values including halfway cases and subnormals.
- **Narrowing.** Optional presence uses the same facts as a Boolean. The interpreter checks the proof at each store and field step. At this checkpoint, proofs attached to locals could not narrow a nested optional field.

### Flow facts and contracts

| Checkpoint | What changed | Tests passed |
| --- | --- | ---: |
| `9e4b3a65d` | Sized and ranged integers, branch and loop facts, assertions, parser and formatter support for contracts | 683 |
| `a0b529700` | Relations and exact offsets between values | 709 |
| `87d792653` | `where`, `ensures`, `predicate` and saved Boolean tests | 727 |

[The checker](checker.md#6-facts-and-contracts) learns, proves, forgets and joins bounds of the form `a − b <= k`. A local names a value plus an offset. Reassigning the local preserves facts about copies of its previous value. A join keeps relations supported by both paths.

The first implementation materialized every implied bound. Storing only stated bounds and following chains on demand changed the [measured cost](checker.md#69-storage-and-cost) as follows.

| Release build workload | All implied bounds | Stated bounds |
| --- | ---: | ---: |
| 1,000 related values, each tested | 39.8 s | 0.05 s |
| 999 assertions in a chain | 7.8 s | 0.06 s |
| 10,000 independent literals, each tested | 1.6 s | 3.5 s |

[Contracts](checker.md#67-contracts) use the same conditions as branches. A caller proves entry clauses and learns successful return guarantees. The body proves those guarantees on every successful exit. Clauses disappear before lowering. An executable predicate remains a Boolean call.

Loop rehearsals must perform the same proofs as the final pass. Repeated predicate expansion once exhausted memory after 18 nested definitions. The nesting limit now bounds that expansion. Comparing a predicate to a Boolean literal preserves the condition it tests.

### Level 0 and the rebuild

The [rebuild](compiler-architecture.md#why-a-rebuild) began at `c287742cc` after the previous implementation at `bdd0f5c22`. The parser, formatter, package scanner, native options, documentation and website remained. The previous test collections moved to [legacy conformance](../conformance/README.md#admitting-a-legacy-program). The first workspace check passed 489 tests.

At `80bd4a89f` the [level 0 pipeline](tasks/Run%20the%20conformance%20programs%20of%20level%200%20on%20every%20engine.md) ran single files on the interpreter and Bun. The workspace passed 640 tests, then 641 after the fourth checker review at `73ccc02eb`. Reviews compared 4,000 generated programs before and after lowering, exercised every three-function call graph, and found issues in recursion, deep input, integer range validation and JavaScript evaluation order.

A generated program exhausted memory by repeatedly doubling a string. Subsequent probes ran under a memory limit. The [stack](tasks/Stop%20on%20a%20call%20stack%20overflow%20on%20every%20engine.md) and [memory](tasks/Stop%20when%20memory%20runs%20out%20on%20every%20engine.md) stops were verified on both engines in `1d58d7c25`, including standard error and exit status 101.
