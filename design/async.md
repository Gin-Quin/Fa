# Async execution

The [concurrency specification](../documentation/advanced/concurrency.md) defines observable behavior. The [decisions](decisions.md#tasks-and-workers) explain the ownership and scheduling rules. The [original plan](archive/2026-12-13/async.md) preserves the A1–A17 numbering used in code, implementation stages and benchmark protocol.

## 1. Calling modes

### 1.1 Entry points and blocking depth

An async declaration can have a blocking entry and a suspending entry. Generate the instances callers need. A function value carries both capabilities. Forming the value adds no call to the enclosing function. A thread-local blocking depth makes a start in a synchronous helper run eagerly when its caller is blocking.

### 1.2 Execution rules

- **A1–A4.** An `await` can let another task run. A direct call that finishes immediately need not switch tasks. Async loops can yield at analyzer-approved back-edges. Synchronous helpers and `for parallel` keep the calling thread until completion. The parallel region joins before the event loop resumes.
- **A5–A7.** `build.asynchronous` or `--asynchronous` overrides detection. Detect reachable starts and suspending awaits from the entry, top level or tests. Starting a task affects order even if its body never waits. Forced blocking mode runs starts eagerly and warns when that can change order. Reject a required blocking operation unavailable on the target (`CONC010`).
- **A8–A10.** Cancellation removes pending waits. Work already running elsewhere may still have effects. A worker serializes calls across internal waits. The main executor waits for its detached tasks before exit.
- **A11–A13.** Include `Cancelled` unless freshness excludes cancellation. A detached task owns its inputs, with the usual last-use rules for move-only values. Blocking starts produce finished tasks. A blocking caller cannot assume a task received from elsewhere has finished.
- **A14–A17.** Flush pending observers before a real suspension. An immediate await can bypass scheduling only when that preserves observable order and cleanup. Use FIFO within each ready queue. `Task.yield()` joins the yielded queue in async mode and does nothing in blocking mode.

## 2. Analyzer

### 2.1 Summaries

Compute suspension, reachable starts and blocking availability to a fixed point across calls and imports. Include conditional requirements for generic methods the body actually invokes. Publish those facts and hash them with the interface. An indirect async call may suspend even when the caller cannot see a concrete body.

Track the [borrows of kept tasks](../packages/analyzer/src/check/tasks/borrows.rs) through stores, results, moves and requirements. A returned task can keep an input alive after the outer call ends. Distinguish readers and writers. A call guaranteed to end its task argument releases that borrow on both success and failure. A skipped optional call or an ambiguous choice of tasks provides no such guarantee.

### 2.2 Facts used by the engines

Bind written arguments and omitted defaults at `start`. Unwind earlier bindings if a later one fails. A detached start must own the necessary values. A kept start can borrow a place only for as long as it remains valid. Preserve the reactive source of a lent place. A detached copy has its own source.

At potential interleavings, invalidate facts about shared mutable module values. Only insert loop yields at `NodeFlags::YIELDS`. Suppress them through nested loops when another task could invalidate the collection under iteration.

## 3. Native

### 3.1 Switched-resume coroutines

[Task lowering](../packages/codegen-llvm/src/lower/tasks.rs) emits an LLVM switched-resume coroutine for a suspending instance. Its promise contains the task header and result. The mode distinguishes a started task waiting at initial suspension and a detached task owning its arguments. A direct await runs the callee immediately. If it suspends, the child records its waiter and completion resumes the caller through a trampoline.

Each suspension has a destroy edge that cancels the wait, runs the active scope cleanups and releases the frame.

### 3.2 Task representation

A `Task` holds a frame pointer, a finished block with the same header or the cancellation sentinel `1`. The [runtime](../packages/codegen-llvm/runtime/fa_runtime.c) defines `FaTask`, including intrusive queue links, state, flags and lending links. The result follows the header. The parent can be an awaiting frame or a tagged join node.

- **Writable arguments.** A task normally borrows the caller's place directly. When it needs another layout, the generated code keeps the view, its optional union box and the destination address in one allocation. `fa_task_write_back` attaches it to the task. With `TASK_WRITE_BACK` set, `parent` points to the tail of a circular list and `task_parent` finds the actual parent link there. The common frame size stays unchanged.
- **A call returning a task.** Native lowering preserves the analyzer's `ResultBorrow` for each parameter. An independent task needs no view. A reader keeps the storage, and the caller sees the call's writes immediately. A writer also keeps responsibility for writing back. A single task reached directly or through optionals and fields takes the record itself. An absent optional ends the borrow immediately.
- **Several possible borrowers.** When the result contains a collection or several task fields, generated visitors walk the result once per view. A visitor can call itself for a recursive collection. Each pending task gets a link to the same record. One extra reference keeps it alive during registration, so an empty result commits immediately. A task passes its reference on to any children in its successful result before releasing it. The last release writes back once. Moving the container or taking an element leaves the links on the tasks.
- **Writable variadic arguments.** A task keeps the argument array and the destinations of its items. The callback copies items back into individual arguments and spread arrays before projecting any converted arguments. A returned reader lets the call publish its writes immediately. The temporary array and any reactive list source live until the last borrower ends.
- **Order of writes.** At completion, before waking a waiter or join, the runtime runs the callbacks in registration order so an inner projection updates its enclosing view first. A callback can pass its record on to a returned task. A finished task runs the callback immediately. On cancellation the runtime detaches the records, destroys the frame and its children, then writes back the changes made before cancellation. Moving a task preserves its frame and all pending writes.

Dropping a queued task unlinks it. Dropping a suspended task cancels its wait and unwinds its owned children. A running chain and its lenders must survive until the chain stops. During a reactive flush the task that declared the running watch and its lenders also stay alive through the callback and its cleanup. Mark them for deferred destruction at the end of the executor turn. Follow a suspended lender’s awaited calls to unlink its wait immediately. With a lender marked, suspend even at a finished task and queue the awaiter so that only a surviving frame resumes. Cancellation skips handlers inside the cancelled task. Its waiter can catch `Cancelled`.

### 3.3 Executor

Each thread owns its executor. New tasks, completions, timers, I/O and remote wakes enter the woken queue. Voluntary and budget yields enter the yielded queue. Prefer wakes while guaranteeing progress for yielded tasks. Check timers during busy ticks. The timer heap orders by deadline and sequence.

A remote producer prepares the result and link under the wait’s lock, then publishes the whole entry with one release compare-and-swap. It retains only the address bits of a sampled inbox head and never accesses the task through the queue after publication. The owner detaches a batch with an acquire exchange and reverses it into FIFO order. Only the owner removes queue membership, clearing the queued state as it unlinks. Cancellation checks once at drop and again after excluding the producer under the wait’s lock, before reclaiming storage. The owner marks remote results for cleanup on completion or when destroying a completed call before it resumes.

Sample registered sources before draining. After parking, recheck the inbox and the last source before sleeping. Shared waits pin the executor before publishing through the end of notification. Shutdown waits for these pins and final source notifications before closing the event descriptor.

Before module cleanup the root suspends if the executor has detached tasks. Completing or cancelling the last one queues the root. The root checks the count again when resumed, since another task can start detached work before that turn. This uses the existing cleanup stack and the same wait on native and WebAssembly.

### 3.4 Workers and parallel loops

Snapshot arguments when submitting a worker call. Discard a cancelled queued call. If execution has begun, discard the unwanted result and account for its cleanup. Keep the pool's initial state for replacement workers. Copy it independently for each worker, preserving the identity of shared handles. Parallel loops use blocking instances.

### 3.5 Frame lifetime

A task waiting on a child retains the storage the child can still use. Removing a timer or a queued job must also remove its wake path. A remote completion cannot reference a released frame.

### 3.6 Fairness

The native executor schedules up to 61 turns per tick. When both queues have work it gives woken tasks the first 30 turns before preferring yielded work. Check timers during the tick. The loop budget samples elapsed time every 128 iterations and yields after a 2 ms slice. Development builds warn about synchronous turns exceeding 50 ms.

See the [starvation](../packages/codegen-llvm/tests/programs/async-starvation.fa) and [long-turn](../packages/codegen-llvm/tests/programs/async-long-turn.fa) fixtures.

## 4. WebAssembly and JavaScript

WebAssembly uses the native coroutine representation. The host drives `fa_run` when tasks are ready or a requested timer fires. JavaScript uses async functions, schedules starts in microtasks and yields to the host for timers and I/O. Cancellation ends the active wait and runs scope cleanup through `finally`. See the [JavaScript implementation notes](../documentation/advanced/concurrency.md#javascript).

JavaScript worker pools count both queued jobs and places granted to submitters against the queue limit.
Before starting a queued job, reserve its place for the oldest waiting submitter. Cancellation removes
a waiter or queued job immediately and passes any released place to the next waiter, even before resumption.

## 5. Waiting for I/O

On Linux the executor uses `epoll` for readiness and `eventfd` for remote wakes. Retry an operation after readiness and register another wait if it would block again. Unregister waits before freeing their storage. An offloaded blocking operation may finish after cancellation, so it must retain its own inputs and release its result.
