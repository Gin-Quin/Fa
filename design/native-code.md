# Native code

The native engine turns the [IR](intermediate-representation.md) into an executable. Like the other engines it reads only the IR and decides nothing about the language. This page specifies how values are stored, how functions call each other and who releases memory.

The engine opens with [level 4](tasks/Implement%20language%20level%204.md) and covers the programs of levels 0 to 3, the [tasks](#tasks) of level 5, and the [sources and observers](#sources-and-observers) of level 6. Its crates are `fa-codegen-native` (`packages/codegen-native`), which writes the code, and `fa-native-runtime` (`packages/native-runtime`), which is linked into each program.

## 1. Principles

1. **One general form first.** Every value of a type has one layout, and every operation one translation. The representations that save memory or time come [after the engine is complete](compiler-architecture.md#rules-of-the-rebuild), one at a time, behind the same functions.
2. **LLVM does the optimizing.** The generated code is direct and repetitive. A local is a slot in the frame, and LLVM keeps it in a register.
3. **The runtime holds what LLVM has no instruction for**: allocation, text, arbitrary precision, output and stops. The generated code holds what depends on the types of the program: layouts, copies, releases, comparisons and printing.
4. **All zeros means empty.** A slot filled with zeros owns nothing, whatever its type. Releasing it does nothing. This one rule replaces most flags about moved values, and the generator leaves out the zeros that [nothing reads](#copies-and-releases-left-out).

## 2. From the IR to a program

```
development   IR ──generate──▶ LLVM IR text ──llc──▶ object ───cc──▶ executable
optimized     IR ──generate──▶ LLVM IR text ──opt──▶ bitcode ──cc──▶ executable
                                              runtime archive ──┘
```

| Step | Tool | Decides |
| --- | --- | --- |
| Generate | [`generate`](../packages/codegen-native/src/lib.rs) | Layouts, calls and releases |
| Split | `opt`, for a unit with [coroutines](#functions-that-wait) in a development build | The parts of a function that waits. `llc` does not know them. |
| Compile | `llc`, or `opt` in an optimized build | Instructions for the target, or optimized [bitcode](#8-units) |
| Link | `cc` with `ld.lld` | Nothing. Removes the unused runtime functions. Finishes the bitcode of an optimized build. |

The target triple gives LLVM the alignments that the [layouts](#3-layouts) rely on. Every function has the `probe-stack` attribute, so that a large frame cannot step over the [guard of the stack](#6-stops-and-limits).

The generator writes LLVM IR as text and runs the LLVM tools as separate processes. `rustup component add llvm-tools` installs `opt` and `llc` in the version of LLVM that `rustc` uses. A distributed `fa` carries them beside Bun in `libexec`, with `rust-lld` and its folder `gcc-ld`.

The generated text never reaches the user, except with `fa compiler llvm <file.fa>`.

An optimized build first moves the code that leads to a [stop](#6-stops-and-limits) out of each function (`hotcoldsplit`). A small function that checks its arguments then becomes small enough to be inlined. On 2026-12-31, this halved the calls between the functions of the compiler written in Fa, and took away 4 % of its instructions for 3 % more work of `opt` and of the linker.

## 3. Layouts

[`layout.rs`](../packages/codegen-native/src/layout.rs) gives each type its LLVM type, size and alignment.

| IR type | Stored as |
| --- | --- |
| Integer range | The narrowest of `i8`, `i16`, `i32`, `i64`, `i128` that holds the range, unsigned when the range has no negative value. A hull beyond both 128-bit types takes `i256`. |
| Enumeration | The narrowest unsigned integer that holds its largest value |
| Fields | The narrowest unsigned integer with one bit per path |
| `Float64`, `Percentage`, `Float32` | `double`, `double`, `float` |
| `Boolean` | `i1`, one byte in memory |
| `None`, member without data | `{}`, no byte |
| `String` | A pointer to a [text block](#text) |
| `BigInt` | A word that holds a small integer, or a pointer to a [block of digits](#big-integers) |
| Record, tuple | A structure with the fields in declared order. One without data takes a byte, so that two of them never share an address. |
| Member with data | Its data |
| Union | `{ tag, payload }`. The tag is the position of the alternative in [kind order](intermediate-representation.md#23-types), in the narrowest unsigned integer. The payload has the size and alignment of the largest alternative. |
| Optional of a value that is never null: a string, a `BigInt`, a function, a task, an observer, a pointer, a `Rec<n>` | This value, or null for `none`. It has no tag. |
| Array, `Bytes` | `{ items, length, capacity }`, with the items side by side |
| Growing array | `{ segments, length, start }`, with the items in [segments](#growing-arrays) |
| Pool | `{ segments, length, start, holes }`: a [growing array](#growing-arrays) whose length counts the slots, and the address of its [free slots](#pools) |
| Columnar | `{ pages, length, holes }`: the addresses of its [pages](#columnars), then the slots of a pool |
| Set, map | An [array of entry addresses](#sets-and-maps) in insertion order and its index of hashes |
| Function | `{ code, environment }` |
| Task | A pointer to its [state](#tasks), in the runtime |
| Source | A pointer to its [node](#sources-and-observers), in the runtime, or null while nobody needs one |
| Observer | A pointer to its [node](#sources-and-observers) |
| `Rec<n>` | A pointer to a heap block that holds the entry `n` of the layout table |
| Pointer | An [address of C](foreign-code.md) |
| Selection | [Where the selected place stands](#references), in an `i64`, then the value of a view when the item can be one |

A **scalar** is a number, a Boolean, a string, a `BigInt`, a task or an observer: a value that one register holds. Every other value is an **aggregate** and is always handled through its address. So is a `Rec<n>`, because a change of its type, its equality and its printing go through its contents as those of a record do. So is a source, because its first reader writes the node in its place.

A type is **managed** when a value of it can own a block: strings, big integers, collections, functions, tasks, sources, observers, recursive types and everything that contains one. The others are copied bit by bit and never released.

### Text

A string points to a block shared by its copies. The block never changes while it has more than one owner.

| Offset | Content |
| --- | --- |
| 0 | Number of references, or −1 for a constant of the program |
| 8 | Length in bytes |
| 16 | Length in UTF-16 code units |
| 24 | The bytes, then some room |

The bytes are UTF-8, in which a lone surrogate takes the three bytes that UTF-8 would give it (WTF-8). Two halves that meet are always joined into the four bytes of their character, so equal strings have equal bytes. A text whose two lengths agree is ASCII, and its positions are byte offsets. Another text is scanned to find a position, from the last character found when it is the same text: a loop over the characters goes through it once. The end of a block forgets this character, since another text can take its address. This follows the [storage decision](decisions.md#strings-utf-16-semantics-utf-8-storage).

A search can match half of a character, so it reads a form in which every code unit has its own bytes: each half of a pair takes three. Only a text that holds a character of four bytes has to be rewritten for it. The result of a replacement or of a split is joined again.

The copy of a string adds a reference. A text added at the end of a place, as `text += part` does, goes into the block of this place when nothing else shares it. The room at the end of a block is at most a fourth of it and grows with it, so a long string made of small parts seldom moves. The length gives the size of the block.

References are counted without atomic operations until [several threads run](#rounds-on-several-threads). The last character found then belongs to one thread, which forgets it as soon as it gives the text back.

### Big integers

A `BigInt` from −2⁶² to 2⁶² − 1 stands in its word: twice its value plus one. A block has an even address, so the lowest bit tells the two apart, and zero stays the empty slot. Generated code writes such a constant and converts such an integer by itself. Copies, releases, comparisons and operations look at this bit first, and most programs never go further.

Any other `BigInt` points to an immutable block shared by its copies: the number of references, the number of digits (negative for a negative integer), then the digits of 32 bits, the lowest first. An integer that fits a word never has a block, so each value has one form. The runtime computes with integers of 128 bits when both operands have three digits at most, else with `num-bigint`, as the interpreter does.

### Arrays

The header of an array or of `Bytes` stands in its slot. The items stand side by side in one block, each with the size of its type.

| Offset | Content |
| --- | --- |
| 0 | Address of the first item, null without a block |
| 8 | Length |
| 16 | Capacity, the number of items that the block can hold |

A new empty array has no block. Another new array and a copy take a block of their exact length, and an insertion into a full block doubles it.

An **inline array** has the same header. Its block takes the whole capacity with the first item, so it never moves and a reference to an item survives a `push`.

A **view** is the temporary header of some items of another array: the address of the first one, their number and a capacity that no array has, 2⁶², which marks it. It owns nothing and is never released. A function borrows it like any array, and an item can be written through it. A slice is a copy of a view.

Generated code finds, copies, moves, releases and compares the items. It also adds one at the end of a block that has room, and takes the last one out. To append a collection, it makes room for all the items once. Items that stand side by side and need no code to be copied go in as a block of bytes, and so do those of a moved array of the same type. The others go in one by one. The runtime does what moves the other items or changes the block, as bytes: it opens and closes the room of an item, swaps, reverses and sorts. The sort calls the generated function that gives the order of two items, and it is stable.

### Growing arrays

A [growing array](decisions.md#growingarray-keeps-stable-segments) never moves an item, so a reference survives a `push`. Its items stand in segments of 8, 8, 16, 32… items, each in a block of its own. A segment ends with the addresses of all the segments up to itself.

| Offset | Content |
| --- | --- |
| 0 | Where the last segment holds the addresses of the segments, null without a segment |
| 8 | Length, which also gives the number of segments |
| 16 | Zero, or for a view the position of its first item with the mark of a view |

The highest bit of a position gives the segment of an item. A `push` that needs a new segment leaves the previous ones as they were. A view therefore stays valid after it, with the addresses that it read.

Only a `push` changes the length. The runtime adds the segments and releases them. Everything else goes through the address of an item, which generated code computes. `join` reads items side by side, so it takes a temporary array that borrows the texts.

### Pools

The [slots of a pool](pools.md) stand in the segments of a growing array, so an element never moves. `holes` is null until an element leaves. It then holds the list of the free slots, a bit for each slot that tells whether it is free, and the number of elements that left each slot. The runtime keeps them, and gives the slot of an address by looking for the segment that contains it.

### Columnars

A [columnar](../documentation/collections/columnars.md) is a pool whose slots stand in **pages**. A page has `P` slots, a power of two between 64 and 4,096 that makes it take 64 KB at most, unless an item takes more than a kilobyte. It holds a column for each field, then its number among the pages.

| Offset in a page | Content |
| --- | --- |
| `P` × the sizes of the fields before this one | The values of a field, side by side |
| `P` × the size of all the fields | The number of the page |

The address of a page is a multiple of `P`. So the address of the page plus a slot tells both, in one word that no other item has. This word is a **row**, the address of an item of a columnar. [`columnars.rs`](../packages/codegen-native/src/columnars.rs) finds the address of a field from it, and the slot of the item from the number of the page. Everything below a field has an ordinary address.

The generator knows at each place whether an address is a row, because the text of each address carries its kind, `Machine::Row` for this one. An operation meets a row in one of three ways:

- **It reads or writes a field.** This is the case of almost every place, and what makes a loop fast: LLVM removes the arithmetic between a row and its page.
- **It needs the whole value**, to copy, print, compare or release it. Two type functions, `gather` and `scatter`, move the bytes of all the fields between a row and an ordinary place. A [move out of a row](../conformance/level-7/columnars/moved-objects.fa) empties the ordinary place, then scatters its zeros in the row. Nothing else knows how a page is made.
- **It gives the item to a function.** Another [version](#4-functions) of the function receives a row. A function value and a function of C have no other version: they receive an ordinary copy, and the caller writes it back if they can change it.

A copy written back is not enough for a function value that observes its argument, keeps it while it waits, or gives a task that can keep it. All of them need the place itself. When the program holds a function type with such a parameter, the columnars of this record keep whole objects, as a pool does. The generator reads the types of all the locals once to know it, so every unit agrees. The items of a recursive type also stay whole, because they stand in blocks of their own.

A loop over 1,048,576 objects of 64 bytes took these times on 31 December 2026, in milliseconds:

| Loop | Array | Pool | Columnar |
| --- | --- | --- | --- |
| Adds an integer field | 2.5 to 3.8 | 3.2 | 0.55 |
| Counts a Boolean field | 2.5 to 3.3 | 3.2 | 0.5 |
| Multiplies two fields | 2.7 to 3.0 | 3.2 | 0.9 |
| Adds a field to another one | 4.5 | 4.6 | 1.05 |
| Reads the eight fields | 3.1 to 3.7 | 3.5 | 2.5 |

The loop still asks for the page and tests the slot of each item, so LLVM computes one item at a time. [A loop for each page](tasks/Read%20a%20columnar%20page%20by%20page.md) would remove both.

### Sets and maps

Each entry has a block of its own, which never moves: a [reference to a value](../documentation/collections/maps.md) survives the insertion and the removal of other keys. The table keeps the addresses of its entries in insertion order, as an array does, so a position finds an entry directly and a removal shifts addresses only. The hash and the equality of a key are type functions.

The index belongs to the runtime. It keeps 32 bits of the hash of each entry. Up to eight entries, a lookup reads them one by one. Beyond, slots, at most half of them used, hold the positions of the entries. A hash takes the first free slot from the one that its low bits give, so a lookup compares few keys. The removal of the last entry only empties its slot. Any other one also goes through the slots to lower the positions after its own.

### Unions

A store between two unions finds the alternative by its tag, converts the payload and writes the tag of the destination. An integer that enters a union with an ordinary and a [wide](intermediate-representation.md#23-types) integer goes to the alternative of its own kind, or to the other one when it is outside its range. A narrowing trusts the proof of the checker and reads the payload directly.

## 4. Functions

A borrowed scalar is passed by value. A borrowed aggregate, and every `mut` parameter, is passed by address. An owned aggregate is passed by address too, and the callee takes its contents.

A place of another type is lent as a temporary value, which goes back to its place after the call. Two places need no copy, because the unit writes a **version** of the function for them: a [row](#columnars), and a place that can't hold `none` for a `mut` parameter that can. Such a parameter becomes a [reference](#references) to the place, null for nothing. A local function needs it, since it can reach the [same item](../conformance/level-7/pools/captured-optionals.fa) through its collection. A function value and a function without a body have one version, so they receive the temporary value.

| Function | LLVM signature |
| --- | --- |
| Cannot fail, scalar result | `iN @f(arguments)` |
| Cannot fail, aggregate result | `void @f(ptr result, arguments)` |
| Can fail | `ptr @f(ptr result, ptr error, arguments)` |
| Async | The same, whether it can fail or not |
| Through a function value | `ptr @f(ptr environment, ptr result, ptr error, arguments)` |

### Failures

A function that can fail returns a **status**: null when it succeeds, otherwise the address where the error was written. The caller gives the address of its own error slot, so the status also says whose failure it is.

- Status equal to the slot given: the callee failed. The error goes to the innermost handler or to the error slot of the caller.
- Another address: a [forwarded callback](intermediate-representation.md#operands) failed deeper. The caller releases its locals and returns the same status, without looking at its handlers.

`forward(callback)` wraps the callback with the address of an error slot of this call. When the callback fails, its error is written there and its address travels up as a status until this call recognizes it. The wrapper is an environment in the frame of the caller, which nobody counts nor releases.

So a function returns a status when it declares an error type or when one of its parameters can hold a function. The signature alone tells it, which keeps the rule valid between units compiled apart. A call through a function value always returns one.

### Closures

An environment is a block with a number of references, the function that releases it and the captured operands. That of a closure which borrows a place and [only serves the calls of its block](#copies-and-releases-left-out) stands in the frame instead, with a number that no copy counts. A capture by `borrow` holds the address of the place, after the captured values. Each function used as a value gets a small entry that reads the environment, then calls the function directly.

The entry lends a borrowed place as the caller lends an argument, at each call. It reads a scalar when the call starts. This is enough to [see every change](../conformance/ir/level-3/live-read.ir): the checker asks for a `mut` parameter when the place can change during the call, and refuses another argument that reaches a place the call changes (`REF013`). For the same reason a string lent to a call needs no reference of its own. A [`followed`](intermediate-representation.md#22-function) number is given by its address, which an observer reads after the call.

### Shared values

A [cell](threads.md) is a pointer to a block of the same form: a number of references, the function that releases the contents, then the contents. So a copy and a release of a cell are those of an environment.

In a program with a parallel loop or a worker, a [lock](../packages/native-runtime/src/locks.rs) of 8 bytes follows the contents. A function that opens the contents of a parameter takes the lock first and leaves it at each exit, unless it is a coroutine. The [rule of the library](threads.md#with-several-threads) makes this enough. A thread that finds the lock taken looks at it again for about a microsecond, then sleeps until it is free.

### Workers

A [worker](threads.md#threads-of-a-native-program) is a cell followed by 16 bytes of the runtime instead of a lock: the place of the worker, then what it shows. `act` calls the same small coroutine as `start`, and gives its frame to the runtime with the handle of the worker.

For a worker that shows some fields, the [generator](../packages/codegen-native/src/workers.rs) writes three functions. One gathers these fields in a new environment, one tells which of them differ in two environments, and one ends the worker. The runtime calls them, so it knows nothing of the types. `worker.read` receives an environment and copies one field out of it.

### Rounds on several threads

A loop marked `parallel` becomes [two pieces](../packages/codegen-native/src/parallel.rs): a function that runs the loop between two values of its counter, and a call of the runtime that takes this function.

- **The function** is written by the ordinary code of a loop. It receives a table with the address of each slot that the rounds name. The [proof of the lowering](lowering.md#rounds-of-a-parallel-loop) says that they never change these slots, only the blocks that the slots lead to. So it starts with its own copy of their bytes, which LLVM keeps in registers. A slot that holds a source is not copied, because the first reader gives it a node there.
- **The [runtime](../packages/native-runtime/src/threads.rs)** opens one thread per core, or as many as the loop asks for, and works on its own thread too. A thread takes a group of rounds, runs it, then takes the next one. Each group is a part of what is left, so the threads end together. Threads are opened for each loop and end with it. A loop inside a round runs on the thread of the round, and so does a loop with a single round.
- **An error** goes to a block of its thread. The runtime keeps the one of the first group that failed. A group stops at its first error, so this is also the one of the first round. No thread takes a group after it.

Only one question is added to a program while a single thread runs: each count of references asks whether others do. If so, the count is atomic. The state of the runtime, such as the text to print or the tasks, exists once per thread, at the place that a table of the thread gives. A `console.log` writes its line in one piece.

### Functions that wait

An async function is a [coroutine of LLVM](https://llvm.org/docs/Coroutines.html): what it needs after a wait stands in a **frame**, a block of the heap. [`coroutines.rs`](../packages/codegen-native/src/coroutines.rs) writes what every coroutine has, and LLVM splits the function into three: the call, what follows a wait, and the cancellation.

The call returns a status as a function that can fail, or 1 when it waits. No error has this address.

1. A callee that never waits returns its status directly. Its caller goes on, and the runtime learns nothing.
2. A callee that waits gives its frame to the runtime, then returns 1. The caller writes its own frame as the caller of that one, and returns 1 too, up to the task.
3. When the wait ends, the runtime resumes the innermost frame. A call that ends leaves its status to the runtime, which then resumes the frame of its caller. This is a loop, so a chain of any length takes no stack.

Every function of the runtime that can wait answers whether the caller has to suspend itself. `task.first`, `task.first_failed` and the drain ask again once resumed.

A callee that can wait receives its own copy of each value without places that it only reads: a string, a `BigInt`, or a union of such values. [Another task can change](../conformance/ir/level-5/changed-arguments.ir) the place of the argument meanwhile.

A cancellation destroys the frames, from the innermost one. Each one ends the loans of the call that it waits for, then leaves its blocks [as a `return` does](#5-ownership).

A blocking call only opens and closes a mode of the runtime, in which nothing asks a caller to suspend itself. The function is the same, and its answer is always a status.

The entry of a closure passes the answer of its function on. It is a coroutine itself only when it has a place of another type to give back after the call.

### Tasks

`start` calls a small coroutine, generated for each function and each way to pass its arguments. It keeps the arguments and waits. At the first turn it calls the function, whose result and error go to a block of the task.

- **An argument that the function owns** moves to the frame, then to the function.
- **A value without places** that the function reads is copied, and released at the end of the task.
- **A place that it reads** is lent as a value: the frame holds the same bits and owns none of the blocks. The header of a [view](#arrays) belongs to a reference that can change before the task ends. A parameter that [an observer follows](lowering.md#reactivity-pass) after the call gets the address itself.
- **A place that it changes** gives its address. A view gives its header too, which the frame keeps.

A task cancelled before its first turn calls `discard f` with the arguments that `f` would own. This function registers what the start of the body registers, then leaves. It stands in the unit of `f`, since only the body tells the destructors. This unit does not know who starts `f`, so each function that owns an argument has one as soon as the program has an async function.

The runtime keeps the state of a task: the innermost frame, how the task ended, its block, the task that started it and the one that waits for it. It counts the references to this state, which come from the handle, the queues and the tasks that it started. The release of a handle ends nothing: the [destructor of the handle](intermediate-representation.md#cancellation) does. A task forgets the starters that have ended, so a long chain of starts does not stay in memory.

[`turns.rs`](../packages/operations/src/turns.rs) decides the [order of the turns](intermediate-representation.md#turns). The runtime reads the monotonic clock before each turn, and sleeps once until the first end time when no task can run. A program that uses the network [waits for its sockets](platform.md#sockets-on-native) instead.

### Sources and observers

[`observers.rs`](../packages/operations/src/observers.rs) of `fa-operations` holds the graph: who depends on what, and which observer runs next. The runtime keeps one for the program and calls the code of the observers. It never borrows the graph while this code runs.

**A source is one word in its owner**, so a program pays for a source only once an observer reads it:

- A new source is a zero, made without the runtime.
- The first `read` during a run, the first `source(path)` or the first `copy` writes the address of a new node there.
- `change` tests the word in place, and calls the runtime only when there is a node.
- A move keeps the word. A release gives the handle back.
- `source_among` always makes a node, which holds the ones of its places.

A path is an array of steps in the frame, each with its kind and the address of its name or of its integer. The runtime walks it as far as nodes exist. Names are compared by their bytes, since each unit has its own constants.

An observer holds its code, its cleanup function, the detached tasks of its last run and the task that declared it. A captured place stands in the frame of this task, which [never moves](#functions-that-wait), or in one of a caller. A constant given to a parameter that an observer follows has a place of its own among the globals of the unit. The runtime counts the task as one that runs during a call of the code or of the cleanup function, so a cancellation from there [waits for the end of the turn](intermediate-representation.md#when-pending-blocks-run) and the places stay.

A closure [reads a borrowed scalar when a call starts](#closures). A block that lends such a place on to its cleanup function therefore receives it [through a `mut` parameter](../conformance/ir/level-6/drain.ir), which has the address of the place and not a slot in the frame of the call.

The end of a turn runs the pending blocks through functions that the first `observer()` gives to the scheduler. The linker thus leaves the graph out of a program with tasks and without observers. The entry of a program that is not async has no turn, so its `defer_drain` runs the pending blocks.

### Entries and module values

The runtime calls one generated function, which runs the entry and gives the status. In a [test file](driver.md) it runs the test whose position is the first argument, so each test has a process of its own and none has arguments. A failed assertion then exits with 1 instead of 101.

The task of an async entry opens before the call. The turns then go on until it has ended.

A module value is a global place. The local that the entry [exposes](intermediate-representation.md#26-statements) has its slot there from its declaration, so a read of the module value is a plain read. The entry releases it after everything else, because the detached tasks can read it until they end.

## 5. Ownership

The [ownership pass](lowering.md#5-ownership) writes every copy, move and destructor call. What is left to the engine is memory.

- **Copy.** A plain read of a stored value and `copy` give an independent value. An unmanaged value is copied bit by bit.
- **Move.** The bits go to the destination and the source is empty: a field or an item is filled with zeros, and so is a local that a later release can still read. A constructor [reads its other operands first](../conformance/ir/level-3/move-beside-read.ir). An array that changes its item type and a `Rec<n>` that becomes a `Rec<m>` get new blocks, and the source keeps the old ones until its release.
- **Lend.** A borrowed argument and a view give the address of the value when both sides have the same type. For another type, a temporary shares the blocks of the value: only these two changes need new ones, released when the loan ends. A source gets its node first, so that both share it.
- **Parameter given another value.** A borrowed parameter that the body [assigns as a whole](../conformance/ir/level-0/parameters-are-copies.ir) starts as a copy that the function owns.
- **Release.** At each exit of a block, each owned managed local declared so far is released, last first, unless it is [certainly empty](#copies-and-releases-left-out). An assignment releases the previous value after it has computed the new one.

A `mut` parameter of another type receives a temporary too. The owner [takes its contents back](../conformance/ir/level-3/lent-changes.ir) when the call ends, whether it succeeds or fails, and keeps the fields that the parameter does not have. An array takes its items back one by one, because the checker refuses a change of its length through another item type. The [exclusive access](decisions.md#mutating-a-member-through-a-wider-union-parameter-2026-12-12) of the argument makes this temporary invisible.

A [variadic parameter](../conformance/ir/level-3/gathered-items.ir) receives a temporary array. Each place lends its value to one item, and each item of a `spread` collection lends its own. The [free slots of a pool](../conformance/level-7/pools/variadic-arguments.fa) lend nothing. When the call ends, the places of a `mut` parameter take their items back, then the block of the array is released. The number of items cannot change in between: the checker refuses it (`EFF016`). No observer looks at the places in between: the lowering [refuses it](lowering.md#loans-of-tasks-and-observers).

### Copies and releases left out

The IR says what each value is, not what it costs: an ordinary value is a copy for each owner. The generator knows two things more about the locals of a function, and LLVM could prove neither of them through the calls of the runtime.

[`held.rs`](../packages/codegen-native/src/held.rs) follows what each local holds where the generator writes: a value, nothing, or unknown when only some paths leave a value. A local without a value yet, or whose value moved away whole, needs no release before its next value nor at an exit, and this next value is written straight into it. Its zeros are written only when a release reads them on another path.

[`copies.rs`](../packages/codegen-native/src/copies.rs) reads the whole function before the first instruction:

- **The last read moves.** A copy of a whole local that no later statement names takes its value. Each path has its own last read. A round of a loop keeps what the next one reads, and a `do` block what its handler reads. A reference to a part of a local counts as this local.
- **A name instead of a copy.** `let origin = side.origin` designates the place when nothing changes `side` nor `origin` as long as `origin` exists. A lent parameter never changes, because the checker refuses an argument that the call changes (`REF013`). A part of a text or of an array, and the contents of a cell, are copied as before. So is everything that an async function receives.
- **A text that grows.** `line + end` adds to the block of `line` when this is its last read, as [`line += end`](#text) does.
- **An environment in the frame.** A closure that borrows a place and that the block only lends to calls [has its environment in the frame](#closures). The types say whether a callee can keep it: in its result, or in another value that it receives. An element of the interface [does](../conformance/ir/level-6/returned-closure.ir), and it can outlive the function that creates the closure. Such a closure, like one that captures nothing, owns nothing and is not released.

A local that a closure, a task or an observer can reach later than the text shows keeps the plain rules. On 2026-12-31, these rules took away, when the compiler written in Fa checks a file, a third of its instructions, more than half of its copies and releases of big integers, and six releases of arrays out of seven.

### Destructors

A destructor must run on a value that owns no memory, so zeros cannot tell whether a local still has its value. [`cleanup.rs`](../packages/codegen-native/src/cleanup.rs) keeps what only the running program knows:

- **A flag for each local** that a destructor can end. `defer_drop`, `drop_if_live` and the `finalize` of a local test it. A declaration and an assignment set it, a move and a drop clear it.
- **The address of each hole**: the [field or the item moved out](../conformance/ir/level-3/moved-fields.ir) of such a local. A destructor receives a complete value and does not know what its caller took from it. While it runs, the runtime holds the addresses of the holes, each with its type, since a record and its first field have the same address. `finalize` and `defer_child` skip a place that is in this list.

The children of `defer_child` wait in another list of the runtime. The outermost destructor empties it at its end, the last child first. A destructor that the list calls leaves its own children there, so a chain of any length takes no more stack. The memory of the whole value goes back afterwards.

### References

A local reference is a slot that holds the address of a place. Reading or writing the reference uses that address, with the type of the place.

- **Nothing.** An optional reference to nothing holds null and reads as `none`. When the place itself can hold `none`, it holds the address of a constant `none`, so that every read has a value.
- **A view** has no place in its owner. The reference keeps it in a second slot and designates this slot. The view of an array is a [header](#arrays) without a block, and that of a string is a new text that the reference owns. When the array [holds itself](../conformance/level-3/recursive/slices.fa), this header stands in the frame and its address takes the place of the block of the `Rec<n>`.

A [selection](intermediate-representation.md#references-returned-by-a-function) carries the place through a return, in one integer:

| Integer | Selected place |
| --- | --- |
| 0 | Nothing |
| Positive | Its address, in a block of the owner |
| Negative | The complement of its offset inside the owner itself |
| The smallest one | A view, which follows |

The caller adds an offset to the address of its own value. Neither side tests what the program already says: an item of a collection always stands in a block, and a selection that is not optional always selects something. A small function such as `at(items, index)` then costs no more than the access that it writes.

### Type functions

Copy, move, release, equality, order, hash and printing depend on the type. The generator writes one internal function per operation and type the first time it needs it. Its symbol is the text of the types, whose end becomes a digest when it is long: every call repeats the symbol, and whole texts were 97 % of the 3.4 GB of LLVM text of the compiler written in Fa. The generator in Fa keeps the text of each type beside its layout, made from those of its parts, because every unit names the same types again. They all walk a type the same way: fields of a record, active alternative of a union, items of a collection. A copy, a move and a loan take two types, that of the source and that of the destination, so they also convert. An equality takes the types of its two sides and tests each pair of alternatives that can be equal. The equality of keys is a function apart, where NaN equals itself.

### Recursive values

A chain of recursive values must not use the stack. The function of a type never enters a `Rec<n>` block itself. It gives the block to the runtime with the function of the contents. The first call visits this block, then those that waited, the last one first. A call from inside an operation only adds its block to the list, and this is enough for each operation:

| Operation | What waits |
| --- | --- |
| Release | The block, freed after its contents |
| Copy, move or loan with another type | The contents of a new block, whose address the parent already has |
| Equality | The two blocks. The answer so far is `true`, and the first difference ends the visit. |
| Hash | The block, whose hash joins the total when its turn comes |
| Printing | The block and its position in the text. The text that follows waits too. |

The search of a key in a table needs its whole answer at once, even inside a comparison or a hash, so it starts a visit of its own. The release of an environment has a list too, since a function can capture another one.

## 6. Stops and limits

A stop calls a runtime function that never returns: it writes what the program printed so far, then the [message](intermediate-representation.md#33-stops), and exits with 101. A checked operation uses the overflow instruction of LLVM when the range is a whole machine type. Otherwise it computes in a wider type and compares: up to `i512`, for the product of two integers beyond 128 bits. The runtime computes the exact value of the message again from the operands.

| Limit | How it is reached |
| --- | --- |
| Stack | The guard page of the system. A signal handler on its own stack recognizes the address and reports `stop: stack overflow`. The [stacks of the blocking calls](threads.md#threads-of-a-native-program) have a guard of their own. |
| Memory | An allocation that the system refuses. The runtime limits its data to the physical memory at the start, so that the system refuses before it has to kill. |

An optimized build can turn a recursion into a loop, as LLVM does in every language. `deep(depth + 1) + 1` then needs no stack, and [a call without end](../conformance/level-0/stops/stack-overflow.fa) runs forever once the overflow checks are off.

Standard output goes through a buffer, emptied when it is full, before a write to standard error and at the end. A terminal also receives each line as it ends.

## 7. The runtime

`fa-native-runtime` is Rust without its standard library, over a few functions of the C library. It is built once with the compiler, as an archive that `fa-codegen-native` contains. The linker keeps the functions that a program calls.

A program calls some functions all the time, and most often for nothing: a release of an empty slot, a copy of a small `BigInt`. The [generator](../packages/codegen-native/src/runtime.rs) writes a short function before each of them. It has the test that spares the call, and an optimized build copies it to its own calls. A new item at the end of an array with room for it goes the same way.

It is the only crate that uses `unsafe`: it receives addresses from generated code. Each exported function turns them into slices or values at its first lines and calls safe code. The algorithms it shares with the interpreter, such as the shortest digits of a float and the order of the turns, live in `fa-operations` (`packages/operations`), so the two engines cannot disagree.

In tests a second build of the runtime counts the live blocks and overwrites what it frees. It gives a new address to each block that changes size. A program that ends normally with a live block fails its test.

## 8. Units

A unit of a development build holds the functions of one file, those of an optimized build can hold [several](#optimized-builds). Each one gives an object, generated [without reading the body of a function of another unit](../packages/codegen-native/tests/corpus.rs):

- **A function** has the same symbol in every unit, from its name in the IR, which is unique in the program. Two functions of the same name are `run` and `run.1` in the IR, and `run#1` in a symbol: LLVM ends with a point and a number the copies that it makes for another unit, and took one [for the other](../conformance/ir/level-2/same-names.ir). A unit declares the functions of the others from their signatures: the modes and the types of the parameters give the whole calling convention.
- **A type function and a module value** stand in each unit that needs them. The symbol of a type function comes from the text of its types, which each type gives once, and the linker keeps one of each. To write each function in a single unit was measured on 2026-12-31: `opt` works 77 s less on the compiler written in Fa, but the linker 102 s more, because it copies the small ones back into each unit.
- **The function that the runtime calls** stands in the unit of the entry.

A build generates and compiles its units at the same time, each one in a single task so that their texts never stand together in memory, and links them.

A [`Linker`](../packages/codegen-native/src/toolchain.rs) keeps the objects of its last links by the text of their units. Their names come from the same texts, and the linker runs in their folder: two builds of the same program give the same bytes, whatever compiler made them. After [an edit](incremental-compilation.md), only the units with another text are compiled. An edit that gives other names to the functions of a unit costs one compilation more, never a wrong object.

The compiler written in Fa keeps the objects [between commands](incremental-compilation.md#between-commands), for every program:

- **A symbol holds the identity** of its function or of its module value, which is the same in all programs. So two programs that share a file share its object.
- **The name of an object comes from the IR of its unit**, before any LLVM IR is written. An object that the linker refuses is compiled again.
- **The linker keeps the units that it optimized** in the same cache (`--thinlto-cache-dir`).
- A development unit gets one pass beside those of the coroutines, `sroa`, which keeps the locals out of the memory. The tests run faster, and `llc` has less to write.

### Optimized builds

A program with hundreds of files would write and optimize hundreds of times the functions of the types that they share. An optimized build therefore joins neighbouring files, up to about one thirty-second of the locals of the program in each unit. A file larger than this share stays alone, so a small program keeps one unit per file. Measured on 2026-12-31 on the compiler written in Fa, on 4 cores:

| Units | Text | Processor time of the build |
| ---: | ---: | ---: |
| 450, one per file | 123 MB | 225 s |
| 32 | 75 MB | 172 s |

Fewer units would share more, but a machine with more cores would then wait for the last ones. The number does not depend on the machine: two of them give the same executable.

The units use the [ThinLTO](https://clang.llvm.org/docs/ThinLTO.html) of LLVM:

1. `opt` optimizes each unit alone and adds a summary of its functions.
2. `ld.lld` reads the summaries and decides which small functions each unit needs from the others.
3. It copies them, then optimizes and assembles all the units at the same time.

A call to a small function of another unit is then inlined, as in a single one. A program of one file has one unit, on one core.

## 9. Tests

| Test | Checks |
| --- | --- |
| [Shared programs](../conformance/ir/) | Output, error stream, status and released memory, without and with optimization |
| LLVM verifier | Every unit that a test builds with the checked runtime. A build of the user skips it: it takes an eighth of the time of `llc`. |
| Golden files | `packages/codegen-native/tests/programs/`: an IR program beside its LLVM IR (`UPDATE_GOLDEN=1` rewrites it: read every change) |
| Runtime | Its functions, called from Rust |
| Fa programs | Every accepted program of the [conformance folders](../conformance/README.md), compiled for the native layout |

The generator refuses a type or an operation that it does not know, with a message that names it. Every valid program of the native target has code, so a refusal is an internal error, and a failure in these tests.

## 10. Decisions

Decided by the lead on 2026-12-25, when the owner opened level 4 and confirmed LLVM.

- **LLVM IR as text, not through the LLVM library.** The compiler stays in safe Rust, links nothing and needs no second executable. A trial compiled and linked a recursive program in 20 ms. The text is also what the tests compare. The previous engine linked LLVM 18 through bindings whose address operations are `unsafe`, and needed a separate `fa-native` helper.
- **ThinLTO, not a single unit or units apart.** Decided on 2026-12-27. A single unit makes the [programs measured](journal.md#optimized-builds-on-every-core) at most 5 % faster, but one core compiles it. Between units optimized apart, LLVM sees no call, and a loop that calls small functions of another file runs up to 5 times slower. The cost is that an optimized build needs the `ld.lld` that comes with `rustc`: another linker cannot read the bitcode.
- **The runtime in Rust, not in C.** It shares its algorithms with the interpreter. Without the standard library, a program that adds two integers takes 10 KB. The conversion of floats to text adds 45 KB to a program that prints one.
- **The digits of `num-bigint` in blocks of the program.** The block of a Rust `BigInt` cannot be a constant of the program. Each operation reads its operands from their blocks and writes a new one. The library adds 65 KB to a program that uses a `BigInt` and nothing to the others.
- **Small big integers without a block.** Decided on 2026-12-31. The compiler written in Fa keeps the ranges of its integers in `BigInt`s, and copied 10 million of them to check 49 lines. In their words, they spare 14 % of the instructions of this check.
- **A short function before some calls, not the runtime in LLVM bitcode.** Decided on 2026-12-31. The linker can copy any small function of a runtime in bitcode, which spares 10 % of the instructions of the same check. But each unit optimizes what it copies, so the link of the compiler takes 40 % more processor time, and `fa` would hold a third archive of 11 MB. The short functions spare about 6 %, and the link takes the same time.
- **Zero as the empty value.** The alternative is one liveness flag per local and per movable field. Writing every zero and leaving LLVM to remove them was the first choice, but it cannot see through a loop of releases: the generator now leaves out [those that nothing reads](#copies-and-releases-left-out).
- **A status that is an address.** A Boolean says that a call failed but not whose failure crosses it. Unwinding through the C library would need tables for every function and a second path for cleanups.
- **One width for float operations.** Each one computes in `double` and rounds once for a `Float32` destination, as the IR [defines it](intermediate-representation.md#25-values). LLVM takes the 32-bit instructions that give the same bits. A power goes through the runtime, because LLVM would replace a square by a product whose last bit can differ.
- **Coroutines of LLVM, not a state machine of the generator.** Decided on 2026-12-27, as the next two. LLVM knows which locals live across a wait and keeps the others in registers. Its frame is private: the runtime only relies on the addresses of the two functions and of the caller at its start, as the libraries of C++ do. The cost is one allocation for each call of an async function.
- **One more run of `opt` for a unit with coroutines.** A development build runs only the three passes that split them. A unit without coroutines keeps its single step.
- **A sentinel, not a second result.** A call that waits answers through the status that a failure uses, so a function value has one convention for every callee.
- **A row in one word, not a pointer and a slot.** Decided on 2026-12-31. A reference to an item of a columnar keeps the size and the convention of every other address, so references, closures, tasks and relations needed no change. The page gives its own alignment to `posix_memalign`. A small columnar pays for it: 40,000 of them with one object of 24 bytes take 560 MB, against 42 MB for pools. Pages of 16 KB save a tenth of it only, because the system gives memory by 4 KB. A copy of the item at each call was the alternative: it loses the changes that an observer or another reference makes meanwhile, and costs a copy for each call in a loop.
- **Reference counts only for what never changes**: text, big integers and the environments of closures. Everything else can change in place, so a copy of it is a real copy.
