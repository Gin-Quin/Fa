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

`state` and `derived` values are declared in a function body or at the top of a module. They can't be exported in this version, nor declared in a namespace, exported or not. A file exports a function that reads or changes them.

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

- Reading `numbers.length` depends on the length, `numbers[2]` on that element, and `settings.database.connections` on that field. A read that fails depends on the element too: adding the missing element or key is a change.
- An index counted from the end, like `numbers[-1]`, also depends on the length. So does a block that looks at the `IndexError` of a missing element, which holds the length.
- Reading a whole value (iterating over it, interpolating it, copying it) depends on all of it. A pattern reads only the parts that it names: `let { x } = point` depends on `point.x`.
- A write changes the path it writes and everything below it. Adding or removing elements also changes the length (or the size).

So a `watch` block reading `numbers.length` does not run again when the value of an element changes, only when the length does. Assigning a number, a string, a boolean, a member of an enumeration or `none` changes nothing when the current value is equal: over `0.0`, `-0.0` leaves `0.0`. The same holds for a union of these, and for a member of a named union without data or whose data is one of these. A collection or an object is not compared, nor is a value of a union that can hold one: assigning one is always a change.

Being reactive is a property of a place, not of a type: `state count = 0` is an `Integer`. What depends on where the value is used:

- A copy is a plain value: `let snapshot = count` reads `count` once, and `snapshot` is not reactive. A collection needs `copy`, as [everywhere](/advanced/memory-management#copies-moves-unique-values-and-shared-handles).
- A reference keeps the place reactive: reading a `use` alias of a reactive value, or a parameter that receives one, depends on this value, and writing it changes this value. A function declared with `mutates numbers` that pushes into a reactive array runs the `watch` blocks that read it. This holds for collections and objects: a number, a string, a boolean, a member of an enumeration or `none` is read when the function is called, so its parameter is a plain value.
- A `derived` value is not a place: it is computed when it is read. A reference can't designate it nor a part of it (`use alias = doubled` is an error); `let alias = doubled` keeps its current value. A lambda that is kept copies a local `derived` value too, and reads one of the top of a file up to date. A local function reads both up to date, so one that reads a local `derived` value can't be kept (`REA006`), nor a lambda that calls it: give it an alias.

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

When a `derived` value runs again, its readers run again only if its result changed. The values that an assignment compares are compared here too. Any other result counts as a change, because comparing two collections would cost more than reading them.

A `derived` value refers to the reactive values it reads. The other local values are copied when it is declared, like those of an [escaping closure](/functions/defining-functions#closures): it never sees a later change to them.

- **A parameter** that receives a collection or an object is the place that the caller gave. During the call, the `derived` value follows what the function changes in it, as it follows a `state` value.
- **A field without `state`** of a local object that has `state` fields can be read. A change of this field alone doesn't run the `derived` value again.
- **A [unique value](/advanced/memory-management#unique-values)** can't be copied, so it is read in place. When it is `mutable`, a `derived` value can't read it, since it wouldn't see it change: declare it with `let` or `state`.

A `watch` block follows the same rules, but can also read a `mutable` unique value. In a generic function, copying a local for one of them needs a [copyable type argument](/advanced/memory-management#unique-values).

## Watch blocks

A `watch` block runs once when it is declared, and again after a value it read has changed. Since it runs where it is declared, the code that declares it has its effects: a function declares `mutates` for the module-level values that its blocks change, as for a direct write.

```fa
state query = ""

watch {
	console.log("Searching for {query}")
}
```

### When watch blocks run

Changing a `state` value doesn't run the `watch` blocks right away: they become pending, and run when the running code gives the thread back:

- before it waits at an `await`: before each wait (of a task, `sleep`, `Task.yield`, a lock, a channel, a file…); an awaited call that returns is not a wait,
- when a long loop of an `async` function or of a `start do` block [lets the other tasks run](/advanced/concurrency#letting-other-tasks-run),
- and when it ends, by returning or by an error: the entry code (the top level of a standalone file, the entry function), a task, a test.

The end of a statement, of an iteration of any other loop or of a call is not such a point: the same changes run the blocks the same way, written one after the other or in a function. To see the work of a block in the middle of the code, wait: `await Task.yield()` runs the pending blocks. A block destroyed while it is pending (at the end of its scope, by `stop()`) doesn't run.

Each pending `watch` block runs once, however many of its dependencies changed, in the order the blocks were declared. When it runs, every `derived` value it reads is up to date: a `watch` block never sees a mix of old and new values.

A `watch` block can write `state` values: the blocks that depend on them become pending, and run after it. A block that writes a value it reads itself, or that a `derived` value it reads depends on, is a compile error (`REA003`). The compiler does not know what a function received as a parameter changes: when such a function changes a value that the block has read, this run doesn't put its own block back on the list. If the pending blocks keep scheduling each other more than 100 times in a row, the program stops.

A `watch` block is not an async context, and can't throw: handle errors with `catch` inside it. To wait for something, `start` a task inside the block: the task belongs to this run of the block, and is cancelled when the block runs again or is destroyed. A `return` ends the run.

### What a block sees

A `watch` block refers to the reactive values it reads, and copies the other local values when it is declared, like a [`derived` value](#derived-values). A [local function](/functions/defining-functions#closures) that it calls keeps its own access to the locals: it reads the current value of a `mutable` one, even if the block also has its own copy. Changing this local alone doesn't run the block again.

A [reference](/advanced/owned-references) made outside the block into a value that other code can change, a `use` or the variable of a `for` over a collection, can't be read in it (`REF023`), since the value may change before the block runs again. Write `use head = values[0]`, or the `for` loop, in the block instead.

A function that the block calls with [requirements](/advanced/requirements) receives the values provided where the block is declared, and the block can't outlive the code that provides them.

The block runs again after later changes, so it knows nothing yet about the reactive values, the module-level values and the unique values that it reads. It keeps what is known of the values that it copies:

```fa
state names = ["first", "second"]

watch {
	console.log(names[0] catch _ => "no name")
}
names.clear()
```

### What the code around it knows

A block can change what the compiler knows of a value: the length of an array, the type to which a check narrowed it, the element that a reference names.

- **Its declaration** runs it, so it ends the facts and the references that a call of the same code would end.
- **An `await`** can run it again. The code after it checks again the values that the block changes, and takes its references again. For a module-level value, [another task](/advanced/concurrency#tasks-and-references) can change it too.
- **A loop** can't wait while it goes over a value that a block changes (`REF012`), nor over a `derived` value that reads one. Go over a copy.
- **An `async` function** keeps what it knows of its parameters while it waits, so it can't receive a value that a block changes (`REF013`). Give it a copy. Nor can it change a value that a block or a `derived` value reads through a variadic parameter or a parameter of another type, which works on a copy until the call ends: give this value to a parameter of its own, of the same type. A function used as a value counts too, when a function of this type changes such a copy. For a local `async` function, the values around it count like parameters.
- **A [task](/advanced/concurrency#tasks-and-references)** can't use a value that a block changes, as long as both exist (`REF013`): the block could run while the task waits. Give a copy to the task. What a [component](/advanced/components#tasks) declares is an exception: its blocks, its event handlers and its tasks take turns to change it.

A `derived` value changes as soon as a value that it reads is written. Check it again after the write, and don't write this value in a loop over the `derived` value (`E-LOOP-4`).

### Cleanup

A `watch` block can end with a cleanup function: when its last expression is a lambda, that lambda is the cleanup. The cleanup function runs before the next execution of the block, and when the block is destroyed:

```fa
state channelName = "general"

watch {
	joinChannel(channelName)

	() => leaveChannel(channelName) -- cleanup: leaves the previous channel
}
```

Like every escaping closure, the cleanup function captures `channelName` by copy: it leaves the channel that was joined, even after `channelName` has changed. This holds for the reactive values declared at the top of a file too. A collection is never copied without a word in the code ([`MEM004`](/advanced/memory-management#explicit-copy)): copy what the cleanup needs in the block, `let previous = copy names`. A `mutable` value declared at the top of a file is read as it is when the cleanup runs.

The end of a scope runs a cleanup function without a word in the code. So a cleanup function can change a module-level value only when its block is a statement of the top level, which ends with the program, or of a [component](/advanced/components). A change of a `state` value written in the cleanup function would change its copy (`REF021`): write it in a function of the top level, which the cleanup calls.

### Lifetime

A `watch` block lives as long as the scope that declared it: like every value, it is destroyed at the end of its scope, and a `watch` block declared at the top of a module lives as long as the program. A block declared in another one ends with the run of the outer block, unless this one gives its subscription to a value declared around it. To stop a block earlier, keep its subscription and stop it:

```fa
state count = 0

let subscription = watch {
	console.log(count)
}

subscription.stop() -- runs the cleanup; `subscription` can't be used afterwards
```

A subscription can be stored, returned or given, and its block lives as long as it does. A block reads the local reactive values of its function in place, so its subscription can't outlive them (`REA006`), and a value that it reads can't be moved meanwhile (`MEM002`):

```fa
function follow = (): Subscription => {
	state count = 0
	watch { console.log(count) } -- error: REA006, `count` ends with `follow`
}
```

A local function whose block follows such a value can be called, and not kept as a value: it could last longer too. A lambda that is kept copies the values that it reads, so its blocks follow nothing around it, but it can't call such a function:

```fa
function makeLoggers = (): Array<() => Subscription> => {
	state count = 0
	function logCount = (): Subscription => watch { console.log(count) }
	let log = logCount()
	count += 1
	[
		() => logCount() -- error: REA006, `logCount` follows `count`
		() => watch { console.log(count) } -- logs 1
	]
}
```

A parameter that receives a collection or an object is the place that the caller gave, and stays so after the call. The block follows this place, which its subscription can't outlive either:

```fa
function logNames = (names: Array<String>): Subscription => watch {
	console.log("names: {names}")
}

state names = ["Ada"]
let log = logNames(names) -- logs `names: ["Ada"]`
names = ["Eve"]
await Task.yield() -- logs `names: ["Eve"]`
```

When the argument is a part that can go away (an item, the value of an optional, an alternative of a union), nothing may take it away after the call. A `push` can move all the items of an array, so it takes them away too, but it moves none in a map, an [`InlineArray`](/collections/inline-arrays) or a [growing collection](/collections/growing-collections). Changing what is inside stays possible:

```fa
type Todo = { title: String, state isDone: Boolean }

function logTodo = (todo: Todo): Subscription => watch {
	console.log(todo.title, todo.isDone)
}

function logFirst = () => {
	state todos = [Todo { title = "Write", isDone = false }]
	let log = logTodo(todos[0]) -- error: REA006, because of `clear`
	todos[0].isDone = true
	todos.clear() -- the block would read an item that no longer exists
}
```

Read the item inside the block instead: `watch { for todo in todos { … } }`. The same holds for a `derived` value, which is computed again after a change: read it inside the block, or give a function that reads it.

An index is read at the call: after `logNames(rows[index])`, a change of `index` changes nothing. The array of a [variadic parameter](/functions/defining-functions#variadic-parameters) belongs to the call, so a block that reads it can't outlive the call.

In a file that is not an entry, a `watch` block at the top starts with the first module-level value that it reads. It must read one, and it can't change one (`EFF003`): the values of the files start in an order that the code doesn't show.

`Subscription` is a type of the prelude, and a [unique value](/advanced/memory-management#unique-values): it moves, `copy` is `MEM003`, a parameter borrows it, and `stop()` consumes it.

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

The same holds for a function that changes several values, and for a loop: the blocks run once, at the next wait or at the end. Only a long loop of an `async` function or of a `start do` block [can wait in the middle](#when-watch-blocks-run).

## Cycles

A cycle between derived values is a compile error, not an infinite loop:

```fa
derived a = b + 1
derived b = a + 1 -- error: cyclic dependency between `a` and `b`
```

The compiler checks every branch of a `derived` expression, even a branch that could not create the cycle at runtime.

## Reactivity and purity

A `derived` expression must be [pure](/functions/defining-functions#pure-functions): the compiler may recompute it, skip it, or evaluate it in a different order. So it can't log, throw, use requirements, modify anything but its own local values, or read a module-level `mutable` value that isn't reactive, directly or through the functions that it calls (`REA002`). The type of a stored function doesn't tell what it prints, so the compiler can't check this one. Put side effects in a `watch` block, which is the only place where they are guaranteed to run exactly once per change.

```fa
derived total = items.length -- fine

derived loggedTotal = do { -- error: a derived value must be pure
	console.log("computing the total")
	items.length
}
```

## Reactivity and concurrency

`state` values, `derived` values and `watch` blocks belong to the thread that declares them. The [tasks](/advanced/concurrency#tasks) of that thread can read and write them, and the pending `watch` blocks run before a task suspends. A parallel loop can't change a `state` value nor read a `derived` one. A worker only receives a plain copy of it. So does a detached `start`: its callee has a copy of each argument, which has no dependents, so a `watch` block of the callee doesn't run again when the caller's `state` value changes (a kept `start` borrows the place, and its callee's blocks follow it).

A worker shows its public `state` fields to the others. An observer that reads `stock.available` runs again on its own thread, after an action of the worker changed it. See [observing a worker](/advanced/concurrency#observing-a-worker).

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

An observed place has a **source**, which knows who read each of its parts. A `derived` value or a `watch` block is an **observer**, which knows the parts that its last run read. A place that no observer can read has no source, and a program without observers pays nothing.

| Question | Where |
| --- | --- |
| What an observer reads and copies, the facts that a block ends, purity, cycles, the comparison of two results | [Checker](../../design/checker.md#10-level-6) |
| The code of an observer, subscriptions that last too long | [Lowering](../../design/lowering.md#observers) |
| Which places get a source, which part each operation reads or changes, `REA003` | [Reactivity pass](../../design/lowering.md#reactivity-pass) |
| The order of the runs, cleanup, tasks of a run, the end of an observer | [IR](../../design/intermediate-representation.md#36-reactivity) |
| Observers in the generated code | [JavaScript](../../design/javascript-output.md#38-observers), [native code](../../design/native-code.md#sources-and-observers) |

A write tells the observers of the part that they are out of date, and runs nothing. Reading a `derived` value then computes it again if a value that it read has really changed. The pending `watch` blocks run at the end of the turn, in the order of their declarations. More than 100 rounds in a row stop the program.

The programs of [`conformance/level-6/`](../../conformance/level-6/) show each rule.
:::
