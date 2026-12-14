# Reactivity

Reactivity is part of the Fa language, not a library or a compilation step bolted on top. A reactive value remembers who depends on it, and updates them when it changes.

```fa
let multiplier = 2
state number = 3
derived multiplied = number * multiplier

watch {
	console.log("Multiplied is {multiplied}")
}

number = 5 -- `multiplied` is now 10; the `watch` block runs again when the code ends
```

## The three keywords

| Keyword | Declares |
| --- | --- |
| `state` | a mutable value that can be observed |
| `derived` | a read-only value computed from reactive values |
| `watch` | a block that runs again when what it reads changes |

`state` and `derived` values are the **reactive values**. `derived` and `watch` do not declare their dependencies: each time they run, Fa records the reactive values they read, and depends on exactly those. The reads made inside the functions they call count too, at any depth.

```fa
state firstName = "Ada"
state lastName = "Lovelace"
state showFull = true

derived label = if showFull { "{firstName} {lastName}" } else { firstName }
```

When `showFull` is `false`, the last computation of `label` did not read `lastName`, so changing `lastName` recomputes nothing.

`state` and `derived` values are declared in a function body or at the top of a module. They can't be exported in this version, nor declared in a namespace, exported or not.

:::note
A `watch` block is code that reacts to changes. Not to be confused with the effects of a [function signature](/functions/defining-functions) (`throws`, `requires`, `mutates`, `invalidates`).
:::

## Reactive collections and objects

A `state` value can hold any type, including objects and collections:

```fa
state numbers = [1, 2, 3]

watch {
	console.log("Numbers are {numbers}")
}

numbers.push(4) -- runs the `watch` block again
```

Reactivity is fine-grained: a read depends on the path it reads.

- Reading `numbers.length` depends on the length, `numbers[2]` on that element (existing or not: a read that fails is computed again when the element is created), `numbers[-1]` on the end of the array (an index counted from the end names its element through the length: every write of an element or of the length changes the end, and a write of the end changes every element; a map's negative key is a key like the others), `settings.database.connections` on that field.
- Reading a whole value (iterating over it, interpolating it, copying it) depends on all of it.
- A write changes the path it writes and everything below it. Adding or removing elements also changes the length (or the size); an addition also changes the element it creates.

So a `watch` block reading `numbers.length` does not run again when the value of an element changes, only when the length does. Assigning a flat value (a number, a boolean, a union of literals) that is equal to the current one changes nothing.

Being reactive is a property of a place, not of a type: `state count = 0` is an `Integer`. What depends on where the value is used:

- A copy is a plain value: `let snapshot = count` reads `count` once, and `snapshot` is not reactive.
- A reference keeps the place reactive: a `use` alias of a reactive value, and a parameter that receives one, are tracked when they are read, and notify when they are written. A function declared with `mutates numbers` that pushes into a reactive array runs the `watch` blocks that read it.
- A `derived` value is not a place: it is computed when it is read. A reference can't designate it nor a part of it (`use alias = doubled` is an error); `let alias = doubled` keeps its current value.

## State fields

A field of a type can be reactive on its own, declared with `state`:

```fa
type Counter = {
	label: String
	state count: Integer
}

mutable counter = Counter { label = "clicks", count = 1 }

derived next = counter.count + 1

counter.count = 5
assert next == 6
```

The object must be `mutable`: a `state` field is still a mutable field, and `let` values are deeply immutable without exception.

`state` is part of the field, like `readonly`: `{ state count: Integer }` and `{ count: Integer }` are not the same type. A value with `state` fields is still accepted where the same fields without `state` are expected, and the reads and writes made through that view are tracked. A copy of an object has the same reactive fields, with no dependents.

## Derived values

A `derived` value is computed when it is read, and is **always up to date**: reading it right after a change gives the new value. It is recomputed only when one of the values it read last time has changed since, and at most once per change, however many times it is read.

A `derived` value declared in a `watch` block, in a `derived` value or in a function they call ends with that run: the block or value that runs reads what it read, so it runs again whenever one of those values changes, even when the `derived` value's result stays the same. To run a block only when a computed value changes, declare the `derived` value where it lives as long as the block.

A `derived` value refers to the reactive values it reads. The other local values it uses are copied when it is declared, like the values used by an [escaping closure](/functions/defining-functions#closures): a later change to them is never seen. A `mutable` local holding a [unique value](/advanced/memory-management#unique-values), which can't be copied, can't be read by a `derived` value: a reassignment of it is not a reactive change, so declare it with `let` or `state`. A parameter its function may change (declared `mutates`) is the place it was given: tracked when that place is reactive, otherwise copied like such a local, so the same body follows a `state` argument and keeps the value a plain one had when the `derived` value was declared (a `watch` block does the same). A `derived` value can't read such a parameter holding a unique value. In a generic function, copying a local or parameter for a `derived` value requires a [copyable type argument](/advanced/memory-management#unique-values) for each type parameter the copy owns.

## Watch blocks

A `watch` block runs once when it is declared, and again after a value it read has changed. Since it runs where it is declared, the code that declares it has its effects: a function with a block body declares `mutates` for the module-level values its blocks change, as for a direct write (a one-expression function, a lambda and the top level infer them).

```fa
state query = ""

watch {
	console.log("Searching for {query}")
}
```

### When watch blocks run

Changing a `state` value doesn't run the `watch` blocks right away: they become pending, and run when the running code gives the thread back:

- before it waits at an `await`: before each wait (of a task, `sleep`, `Task.yield`, a lock, a channel, a file…); an awaited call that returns is not a wait,
- and when it ends, by returning or by an error: the entry code (the top level of a standalone file, the entry function), a task, a test.

The end of a statement, of a loop or of a call is not such a point: the same changes run the blocks the same way, written one after the other or in a function. To see the work of a block in the middle of the code, wait: `await Task.yield()` runs the pending blocks. A block destroyed while it is pending (at the end of its scope, by `stop()`) doesn't run.

Each pending `watch` block runs once, however many of its dependencies changed, in the order the blocks were declared. When it runs, every `derived` value it reads is up to date: a `watch` block never sees a mix of old and new values.

A `watch` block can write `state` values: the blocks that depend on them become pending, and run after it. A block that writes a value it reads itself is a compile error. If the pending blocks keep scheduling each other more than 100 times in a row, the program stops.

A `watch` block is not an async context, and can't throw: handle errors with `catch` inside it. To wait for something, `start` a task inside the block: the task belongs to this run of the block, and is cancelled when the block runs again or is destroyed.

A [local function](/functions/defining-functions#closures) called by a `derived` value or a `watch` block keeps its own captures. A nonescaping function reads a `mutable` local at each call, even if the observer also reads its own copy of the local. Changing the local alone does not trigger a new run. The restriction on reading unique mutable locals in a `derived` value also applies through a function call, including at a generic instantiation.

Like a `derived` value, a `watch` block refers to the reactive values it reads, and copies the other local values it uses when it is declared. A [unique value](/advanced/memory-management#unique-values) can't be copied: the block refers to it, and it can't be moved while the block may run. A [reference](/advanced/owned-references) made outside the block into a value that other code can change, a `use` or the variable of a `for` over a collection, can't be read in it, since the value may change before the block runs again: write `use head = values[0]`, or the `for` loop, in the block instead. A function it calls with [requirements](/advanced/requirements) receives the values provided where the block is declared, and the block can't outlive the block of code that provides them.

What the compiler knows about a reactive value (its length, the member a check narrowed it to) lasts until the pending `watch` blocks may run, at an `await`: check it again after it; the same holds for a module-level `mutable` value, which a `watch` block may change. The declaration of a block changes only what that block changes, as a call of it would. A [reference](/advanced/owned-references) below a value that a `watch` block of the file changes ends at an `await` too: declare it again after it. A loop can't go on over a collection that a `watch` block of the file changes across an `await`, as across a call that changes it, nor over a `derived` value that reads what such a block changes. A function keeps what it knows about a parameter while it waits: an `async` function can't be called, nor started, with a value that a `watch` block of the file changes, nor with a module-level value that can change, which [another task](/advanced/concurrency#tasks-and-references) may change too (`REF013`: give it a copy). A `derived` value changes as soon as a value it reads is written: check it again after the write. A `watch` block or a `derived` value runs again after later changes, so it knows nothing about the reactive values, the module-level values and the unique values it refers to, only about the values it copies:

```fa
state names = ["first", "second"]

watch {
	console.log(names[0] catch _ => "no name")
}
names.clear()
```

### Cleanup

A `watch` block can end with a cleanup function: when its last expression is a lambda, that lambda is the cleanup. The cleanup function runs before the next execution of the block, and when the block is destroyed:

```fa
state channelName = "general"

watch {
	joinChannel(channelName)

	() => leaveChannel(channelName) -- cleanup: leaves the previous channel
}
```

Like every escaping closure, the cleanup function captures `channelName` by copy: it leaves the channel that was joined, even after `channelName` has changed.

### Lifetime

A `watch` block lives as long as the scope that declared it: like every value, it is destroyed at the end of its scope, and a `watch` block declared at the top of a module lives as long as the program. To stop it earlier, keep its subscription and stop it:

```fa
state count = 0

let subscription = watch {
	console.log(count)
}

subscription.stop() -- runs the cleanup; `subscription` can't be used afterwards
```

The subscription is a `Subscription`, from the prelude. It is a [unique built-in owner](/advanced/memory-management#unique-values): it moves, `copy` is `MEM003`, parameters borrow, and `stop()` consumes it. A copied counted subscription handle is not part of the language.

## Batching

The changes made until the code waits or ends are applied together: the `watch` blocks that depend on them run once, and never see a change made halfway:

```fa
state width = 10
state height = 20
derived area = width * height

watch {
	console.log("Area: {area}")
}

width = 30
height = 40
assert area == 1200 -- `area` is always up to date
await Task.yield() -- the `watch` block runs once, here, and logs "Area: 1200"
```

The same holds for a function that changes several values, and for a loop: the blocks run once, at the next wait or at the end.

## Cycles

A cycle between derived values is a compile error, not an infinite loop:

```fa
derived a = b + 1
derived b = a + 1 -- error: cyclic dependency between `a` and `b`
```

The compiler checks every branch of a `derived` expression, even a branch that could not create the cycle at runtime.

## Reactivity and purity

A `derived` expression must be [pure](/functions/defining-functions#pure-functions): the compiler may recompute it, skip it, or evaluate it in a different order. So it can't log, throw, use requirements, modify anything but its own local values, or read a module-level `mutable` value that isn't reactive. Put side effects in a `watch` block, which is the only place where they are guaranteed to run exactly once per change.

```fa
derived total = items.length -- fine

derived loggedTotal = do { -- error: a derived value must be pure
	console.log("computing the total")
	items.length
}
```

## Reactivity and concurrency

`state` values, `derived` values and `watch` blocks belong to the thread that declares them. The [tasks](/advanced/concurrency#tasks) of that thread can read and write them, and the pending `watch` blocks run before a task suspends. A reactive value can't be read or written in a parallel loop, and a worker only receives a plain copy of it. So does a detached `start`: its callee has a copy of each argument, which has no dependents, so a `watch` block of the callee doesn't run again when the caller's `state` value changes (a kept `start` borrows the place, and its callee's blocks follow it).

## Where to use it

The obvious place is a user interface, where reactivity replaces the virtual DOM, hooks and signals that JavaScript frameworks had to invent because the language did not provide them. [Components](/advanced/components) are built on it.

But nothing about it is specific to the frontend:

```fa
state settings = loadSettings()

derived poolSize = settings.database.connections

watch {
	connectionPool.resize(poolSize)
}
```

:::info
Because reactivity is part of the language, you can use it on the backend too, to keep derived state, caches or connection pools in sync declaratively rather than imperatively.
:::

:::implementation
## Implementation details

Reactivity is push-pull signals, implemented by a small runtime library, the same on every target. Values that are not reactive never carry reactive metadata, and code that never touches a reactive place is compiled as if reactivity did not exist.

### The graph

- **Source**: each reactive place has a version number and a list of observers. A reactive collection or object has one source for the whole value and, created on the first read that needs them, sources for its length or size, for each element or key read individually, for each field, and for the end of an array (every element read through a negative position: `FaSource.position`, natively `fa_source_child` of kind 3, which gives the element's source for a position from the start). A write bumps the version of the source it writes, of the sources below it, of the length when it adds or removes elements, and of the whole value; a write of an element or of the length of an array bumps its end, a write of its end bumps every element (`faNotify`, `fa_notify`). The analyzer says which index steps are positions (`ReactiveStep::Position`: an `Array`, `InlineArray`, `GrowingArray` or `OrderedColumnar`) and which are keys.
- **Field sources**: the source of a `state` field belongs to its object (natively a child of the object's source, which the object holds in a hidden last field that a move carries, a copy starts null and the object's drop frees; on JavaScript by the object in a weak map), created on demand (natively, by a read or a write only while an observer is computed, outside one a read tracking nothing and a write having no dependents; and when given to a parameter its function mutates or to a loop's element). A relation side's source is a child of its object's source too, natively (in a program with reactivity, every type with relation sides has the slot). A `use` of a `state` field, or of a place below one, reaches it again from the value of its declaration: `use count = counter.count` tracks and notifies the source of `count` in `counter`.
- **Derived**: a node with a cached value, a `dirty` flag and the list of the sources it read during its last computation, with their versions. A source lists its observers; an observer is in that list exactly when the source is in its own, so natively a tracked read tests the shorter of the two lists before recording the source in both (`subscribe`). Each entry records its position in the other list. Removing an entry moves the last one into its place and updates the opposite index in constant time.
- **Watch**: a node with the same list of dependencies, a cleanup function, and the tasks started by its last run.
- **Tracking**: a thread-local "current observer". The compiler instruments every read of a reactive place with `track(source)`, which records the source in the current observer (a read of an element tracks the element's source, created on demand even when the read fails), and every write with `notify(source)` (a `push`, an ordered columnar's `add` or a `getOrInsert` also notifies the source of the element it creates, found by an existing-only lookup, `FaSource.item` and `fa_source_item`: none is created per addition). Since functions are monomorphized, a function that receives a reactive place gets its own instance, instrumented for it; the instances for plain values are untouched. On JavaScript, where a function is otherwise emitted once, a function that receives a reactive place (or a value with reactive fields) is emitted once per combination of reactive parameters.
- **A reference to an element**: the variable of a `for` over a reactive array that the loop writes through has a source of its own, as a parameter has, held beside it: the child of its collection's source (evaluated once, before the loop) at the round's index, made by the first write of the round (JavaScript: `lists$s?.index(position)`; natively `fa_source_child(<collection's source>, 2, position)` at the write, from the collection's source evaluated before the loop and the slot of the position; a lambda or a kept `start do` of the body that captures the variable gets the child in a slot of its environment, as a parameter's source). Its reads are not tracked: the loop already read the collection whole.
- **Local calls in observers**: a native observer borrows the slots a local function needs, including its source slots. If a function also reads mutable captures, the observer keeps the function’s borrowed environment separate from its own copies. A function that already copied its captures lends its existing closure.
- **Observers over a `mutates` parameter**: in the instance for plain values it is copied when the observer is declared, like a `mutable` local; in an instance that may receive a reactive place the copy is made only when the parameter has no source (JavaScript: `value$s ? value : copy`; native: the environment holds the address of the place or of the copy, which its release destroys only if it was made).

### Push, then pull

- **Push**: `notify` walks the observers transitively. A derived node is only marked `dirty` (its value is not computed); a watch node is added to the thread's pending queue, once.
- **Pull**: reading a derived value that is `dirty` checks the versions of its recorded sources (recursively pulling the derived ones); if one changed, it recomputes, recording a fresh dependency list. This is what makes `derived` values always fresh and computed at most once per change.
- **Flush**: the pending queue runs in declaration order (each node has a sequence number). Natively each pending block records its queue position. The flush takes a batch and uses the array merge sort if the batch is out of order. Each run first calls the cleanup and cancels the tasks of the previous run, then runs the block under tracking. The flush repeats while blocks become pending, and stops the program after 100 rounds.

### When the flush happens

The flush points are lexical, at any depth, and a statement end is none of them: before each wait of an async instance (an awaited task once evaluated, except a task awaited at once, whose first wait or end flushes, a primitive's wait after its arguments, before the runtime attempts it; a worker call and `WorkerPool.submit` when they return), when a task's body ends, by returning or by an error (native: before `fa_task_finish`, when the coroutine's `mode` says it is a task; JavaScript: `faRunTask`, a microtask after the body ends), and when the entry code or a test ends, by returning or by an error, a stop excepted (native: before the end of `main` or of a test releases the sources, and before an uncaught error is reported; JavaScript: `faRun`, and `faRunTask` for the root task of an asynchronous program). The `watch` blocks of the scope that ends are destroyed first, so only blocks that outlive it run there. An awaited call, and a task awaited at once as a direct call (`await start f()`), are not flush points. A blocking instance doesn't flush at its `await`s, `cancel()` and the drop of a task don't flush. On JavaScript, a program without `watch` blocks doesn't carry `faFlush`: these points call `faFlushed()`, which calls `faReactive.flush`, set by `faWatch`.

### Scope cleanup

During a native flush, the watch block and its previous cleanup borrow the frame of the task that declared the block. If either cancels that task, the executor defers its destruction until the end of the turn, when the new cleanup can run with the locals still alive.

At the end of the scope of a `watch` block, or on `stop()`, the generated code calls `dispose(node)`: run the cleanup, cancel its tasks, remove the node from the observer lists of its sources. A derived node is disposed the same way. A derived node remembers the observer being computed when it was declared (`owner`): a read of it by that observer records what the node read, at the versions it saw (natively, its staleness too), instead of the node. The `followed` mark skips repeated reads until the node recomputes. On JavaScript, the mark also expires when the owner starts another run, so a closure that kept the node renews its dependencies (`faTrack`). On native, this is the ordinary destruction at scope exit (`Cleanup::Release`, `fa_reactive_drop`), which also frees the sources of the scope's `state` values, its derived values and its `watch` blocks written as statements: a freed source leaves the reads of its observers (one that hadn't seen its last version stays outdated until its next run), its children go with it, and a block the runtime is using (pending in the flush's batch, or running) is freed when the runtime lets go of it. A `watch` whose `Subscription` is used (kept, returned, stored) is disposed there and freed at the program's end, after the module's values are dropped (`fa_reactive_release`, after the detached tasks of an asynchronous program ended). A variadic parameter's list source (`faListSource`, natively `fa_list_source`) takes the full length of the argument array, including plain arguments and spreads. In a call mixing arguments and spreads, only positions before the first spread have sources. A negative position counts from that length to reach the given argument's own source. The list source is freed at the end of the call's statement. If a started or returned task borrows the items, the last such task releases the source when it ends. On JavaScript, which has no destructors, the compiler emits the `dispose` calls explicitly at every exit of the scope (end of block, `return`, `break`, error propagation), and on the cancellation stack of the task that owns the scope.

### Compile-time checks

The checker records the copyability conditions for a `derived` value and the ordinary mutable captures of local functions it calls before propagating generic copy conditions (`finish_copied_params`). A unique type argument for a copied parameter gives `MEM003` at instantiation.

The cycle check on `derived` values and the check that a `watch` block doesn't write what it reads use the static "may read" and "may write" sets of each expression, over every branch and every function it may call.

At each `await`, the facts of every reactive place (`state` and `derived` values) and of every module-level `mutable` value (which a `watch` block may write) are forgotten, whatever the depth. The declaration of a `watch` block applies the block's effects there, as a call of its body (`check/reactivity.rs`): they are effects of the declaring code, so its callers forget what they change by the ordinary effects of the call; a statement end and a call are no flush points. A write of a reactive place forgets the facts of the `derived` values at once. The body of a `watch` block or of a `derived` value starts without the facts of the reactive places, the module-level values and the unique locals it refers to. The facts of a parameter stay at an `await`: a place given to an awaited call of an `async` function or to a kept task (a `start`, or a call whose result is a task that borrows it: `borrow_arguments`) is lent when it is reactive or module-level (`place_kinds`), and refused (`REF013`) when the file's walk ends if an effect of a `watch` block of the file may overlap it, or always when it is below a module-level `mutable` or `state` value (`is_shared_place`: another task may change it), unless the top level of a program or a test lends a value of the file that only it names (`top_level_only`; another file's value and an export always count) (`Tasks::lent`, `finish_flushed_references`). Only a place lends (a name, a member, an item; a spread its source), not a loaded value (a number), a `copy` nor a shared handle (`SyncKind::is_handle`); a detached `start` and a worker's call copy their arguments.
:::
