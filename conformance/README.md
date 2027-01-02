# Conformance programs

Fa programs with their expected behavior. Every engine must run an admitted program with the same result, and the checker must report exactly the diagnostics a program announces.

## Layout

| Folder | Content |
| --- | --- |
| `level-N/` | One Fa file per case. The checker verifies the expected diagnostics. Each accepted program runs on every active engine. |
| `modules/level-N/` | One directory per case, with `main.fa` and the files or folders it can name. |
| `ir/level-N/` | Programs written in the [text form of the intermediate representation](../design/intermediate-representation.md#27-text-form). Every engine runs them, so that an engine is tested without the stages before it. |
| `edits/` | Projects edited step by step, with the commands to run between two edits. `just self edits` checks that `fa` answers the same with the [results of its earlier commands](../design/incremental-compilation.md#between-commands) and without any. |
| `legacy/` | Programs awaiting individual review. Robustness tests can read their source without accepting their old expectations. |

The [compiler architecture](../design/compiler-architecture.md#language-levels) lists the levels. A level folder appears when work on its level begins.

At level 3, each folder covers one part of the ownership rules:

| Folder | Behavior |
| --- | --- |
| [`ownership`](level-3/ownership/), [`moves`](level-3/moves/) | Explicit copies, last uses and partial moves |
| [`references`](level-3/references/) | Local, returned and dependent references, and views |
| [`effects`](level-3/effects/) | Changes through parameters, captures, module values and callbacks |
| [`requirements`](level-3/requirements/) | Values supplied by the scope of a caller |
| [`contracts`](level-3/contracts/) | Guarantees about the state before and after a call |
| [`recursive`](level-3/recursive/) | Types that contain themselves, including deep values |
| [`large-types`](level-3/large-types/) | Copies and equalities of types with many parts: unions, hidden fields, recursive values inside |
| [`destroy`](level-3/destroy/) | Destruction on each exit, in `.foreign.fa` files because only these can declare a destructor |
| [`list-items`](level-3/list-items/) | Items that an `if` or a `for` of a list moves, copies or destroys |

The [IR programs](ir/level-3/) exercise the same instructions without the checker.

At level 5, each folder covers one part of [tasks and cancellation](../documentation/advanced/concurrency.md):

| Folder | Behavior |
| --- | --- |
| [`await`](level-5/await/), [`blocking`](level-5/blocking/) | Async calls and values, awaited or run to their end by synchronous code |
| [`start`](level-5/start/), [`detached`](level-5/detached/) | Tasks that a value keeps, and tasks that nothing keeps |
| [`cancel`](level-5/cancel/), [`errors`](level-5/errors/) | Cancellation, cleanup, and the errors that a waiter receives |
| [`combinators`](level-5/combinators/), [`generics`](level-5/generics/) | `Task.all`, `Task.any`, `Task.settled`, and types inferred from tasks |
| [`loans`](level-5/loans/), [`turns`](level-5/turns/) | Places used by a pending task, module values between two turns, and the order of turns |
| [`owned`](level-5/owned/) | Moves of tasks, and of the values that hold one |
| [`resources`](level-5/resources/) | When a task destroys what it owns, in `.foreign.fa` files |
| [`list-items`](level-5/list-items/) | Waits between the items of a list |

The [IR programs](ir/level-5/) check the scheduler alone.

A program must print the same lines on a slow machine:

- The end of a task, `await`, `cancel()` and `Task.yield()` give a certain order.
- Two timers need about 100 ms between their ends. A task that is cancelled while it sleeps needs as much time left.
- [A loop of an async function](../documentation/advanced/concurrency.md#letting-other-tasks-run) can let the other tasks run at any round. Put it in a function that is not async, or make the output independent of its turns.

At level 6, each folder covers one part of [reactivity](../documentation/advanced/reactivity.md):

| Folder | Behavior |
| --- | --- |
| [`watch`](level-6/watch/), [`cleanup`](level-6/cleanup/) | When blocks run and in which order, and what each run leaves to its cleanup function |
| [`derived`](level-6/derived/) | Values computed when they are read, at most once per change |
| [`subscriptions`](level-6/subscriptions/) | Blocks that a value holds, stops or moves |
| [`fields`](level-6/fields/), [`collections`](level-6/collections/) | The part of an object or of a collection that a read follows and that a write changes |
| [`functions`](level-6/functions/), [`references`](level-6/references/) | Reactive values behind parameters, closures and references |
| [`turns`](level-6/turns/), [`errors`](level-6/errors/) | Pending blocks at a wait, at the end of a task, after an error and at a stop |
| [`facts`](level-6/facts/) | What the compiler still knows after a wait or the declaration of a block |
| [`resources`](level-6/resources/) | Resources that blocks and derived values refer to, in `.foreign.fa` files |
| [`list-items`](level-6/list-items/) | A block that follows what an `if` or a `for` of a list reads |
| [`components`](level-6/components/) | Elements, instances and their trees, rendered to a value. The projects with several files add [renderers and primitives](modules/level-6/renderers/), and [components on a display](modules/level-6/display/). |

A block prints at each of its runs, so that a missing run and a run too many both show.

The [display project](modules/level-6/display/) has a renderer that prints each operation: an element created, a property given, a child inserted or removed. Each file of its [`cases/`](modules/level-6/display/cases/) exports a component, and [`main.fa`](modules/level-6/display/main.fa) shows it, then clicks on buttons by their text or writes in text fields. Read the printed operations before accepting them: one that changes nothing on the display is a mistake. The [project of ended elements](modules/level-6/functions-of-ended-elements/) calls the functions that a platform received after the end of their element. The [project of written values](modules/level-6/values-written-by-the-platform/) has a platform that writes a mutable property, whose value the program refuses or changes. The [project of displays together](modules/level-6/displays-together/) opens and closes several ones.

At level 7, each folder covers one part of the last level:

| Folder | Behavior |
| --- | --- |
| [`iterators`](level-7/iterators/) | Collections read element by element: the order of the callbacks, what they can change, and when an element is destroyed |
| [`compile-time`](level-7/compile-time/) | [Values, conditions, loops and schemas](../design/compile-time.md) that the compiler computes. The projects with several files add [constants of other files](modules/level-7/constants-of-files/) |
| [`json`](level-7/json/) | Values written and read as JSON: each type, each error with its place, and texts read by the compiler |
| [`pools`](level-7/pools/) | [Elements that keep their place](../design/pools.md): the references that each change ends, the slots used again, loops, equality and reactive code. The [displays](modules/level-6/display/cases/Pools.fa) show rows that follow their element. |
| [`columnars`](level-7/columnars/) | [Pools stored by column](../design/native-code.md#columnars) on native: objects read, changed and given to every kind of function, over several pages. A columnar has the rules of a pool, so the programs of `pools` show them. A project of [several files](modules/level-7/columnars-of-files/) keeps some objects whole. |
| [`priority-queues`](level-7/priority-queues/) | [The queue of `std.collections`](../documentation/collections/priority-queues.md): the order with and without a comparator, equal items, and who owns each item |
| [`relations`](level-7/relations/) | [The two sides of each relation](../design/relations.md): what each write and each removal does to the other side, which code can name an element with its links, and reactive code. [One program](level-7/relations/random-changes.fa) compares random changes with a naive model. The projects with several files [share a relation](modules/level-7/relations-of-files/). |
| [`concurrency`](level-7/concurrency/) | [Values shared by the tasks](../design/threads.md) of one thread: locks, channels and atomics, with the order of those who wait |
| [`parallel`](level-7/parallel/) | [Loops whose rounds run on several threads](../design/threads.md#the-rounds-of-a-loop), on native: their results, their errors, what they can share, and each change that the compiler refuses |
| [`workers`](level-7/workers/) | [Workers](../design/threads.md#workers): the order of the actions, their cancellation, what crosses, what the others see of a worker, and each use that the compiler refuses. A program with several callers only prints what no order changes. A project [splits them into files](modules/level-7/workers-of-files/). |
| [`foreign`](level-7/foreign/) | [Functions of the C library](../design/foreign-code.md), called on Bun and native: the interpreter has no C. A project adds [a type that owns memory of C](modules/level-7/resource-of-c/). The [tests of the command](../packages/cli/tests/command/foreign.rs) build a library and link it. |
| [`files`](level-7/files/), [`processes`](level-7/processes/), [`http`](level-7/http/), [`time`](level-7/time/) | [Functions of the platform](../design/platform.md), on Bun and native. A program that writes files makes its own folder, and a server lets the system choose its port, because programs run at the same time. [Other tests](../packages/driver/tests/server.rs) write the bytes of HTTP, and a [page](../packages/driver/tests/page.rs) talks to a server. |

The [command tests](../packages/cli/tests/command/compile_time.rs) cover what the compiler reads outside the sources: the configuration, the date of the build and files.

## Programs with several files

Start with the [scoreboard](modules/level-2/scoreboard/main.fa). Its [records](modules/level-2/scoreboard/records.fa) file exports a generic type and a partially applied function. Its [standings](modules/level-2/scoreboard/standings.fa) file loads a map once, filters it and finds a winner. Run it from the repository root with `cargo run -p fa -- run conformance/modules/level-2/scoreboard/main.fa`.

The [explicit paths case](modules/level-2/explicit-paths/main.fa) selects a local function, a neighboring value and a root value with the same name. The [bare neighbor](modules/level-2/bare-neighbor/main.fa) and [missing folder member](modules/level-2/missing-folder-member/tools/read.fa) cases each require `E-DECL-1`. The [command tests](../packages/cli/tests/command/module_paths.rs) also add and remove files between runs.

The [level 3 copy case](modules/level-3/copy/main.fa) imports a generic function through `folder.tools.duplicate`. Changing its result leaves the caller's original array intact. The [search case](modules/level-3/search/main.fa) checks short-circuiting and failure through a callback, with `use` naming both module declarations and local places.

Keep the output, standard error and exit status in `main.fa`. Put each diagnostic on the line that produces it in the file that owns that line. A [stop location](modules/level-2/field-location/main.fa) uses a path relative to the case directory. A [refusal](modules/level-2/pattern-error/first.fa) can come entirely from a neighboring file.

The [corpus check](../packages/conformance/tests/levels.rs) reads the files and verifies that the case announces an expectation. The [driver](../packages/driver/tests/conformance.rs) compares diagnostics by file, line, severity and code. Each program is compiled for JavaScript and for native code. The IR of each target runs in the reference interpreter, then on Bun with direct and presented output or as a native executable without and with optimization. Use `cargo test -p fa-driver --test conformance` for both single-file and multi-file cases.

## Admitting a legacy program

A program can leave `legacy/` once work on its level begins. Read it, check its expectations against the [documentation](../documentation/README.md), then move it to its level folder. A program that describes a behavior the documentation does not support is corrected or deleted, never admitted as it is.

`legacy/` keeps the four original collections apart, because their expectations were written for different harnesses.

| Folder | Origin | Expectations |
| --- | --- | --- |
| `legacy/analyzer-cases/` | Checker cases | Diagnostics and types on the lines that produce them, sometimes printed output |
| `legacy/programs/` | Programs run on Bun, Node.js and the web | Printed output, exit status, standard error |
| `legacy/native-programs/` | Programs run natively and on WebAssembly | Printed output, exit status, signal |
| `legacy/repros/` | Reproductions written during reviews | Mostly none: a first line `-- refused: CODE` for the refused ones |

## Expectations

An expectation is a `--` comment whose first word is a key followed by a colon.

| Comment | Meaning |
| --- | --- |
| `-- target: bun` or `-- target: native` | The program concerns this target only, because another one [bounds an `Integer`](../documentation/values/numbers.md#compatibility-with-javascript) differently. Without this comment, the program does the same on every target. |
| `-- needs: threads` | Some rounds of a parallel loop, or some blocking calls, wait for others. The interpreter runs them one by one, so it leaves the program out. |
| `-- prints: text` | One line of standard output. Lines are compared in order and exactly. |
| `-- exit: N` | The exit status. It is 0 when the comment is absent. |
| `-- stderr: text` | One line of standard error. Lines are compared in order and exactly, so a stop announces its two lines. |
| `code -- error: CODE` | The checker reports this diagnostic on this line. |
| `code -- warning: CODE` | The checker reports this warning on this line. |

A program without `-- error:` must check without errors. In a program of `ir/`, an expectation is a comment alone on its line. A `--` inside a string is not a comment.

The legacy collections use more keys (`-- file:`, `-- pending:`, `-- skip-target:`, `-- type name: Type` and others). Each one is added to this table when a level needs it.
