# Implementation decisions

Keep a decision here when a future contributor could reasonably choose differently without knowing **why** we chose this rule. Use a heading that states the choice under the relevant topic. Explain the reason briefly. Include the date and who decided when known. Revise an existing entry in place when the choice changes, preserving links to it.

[Language documentation](../documentation/README.md) defines the language. Link to it or to the [compiler architecture](compiler-architecture.md) and component designs for details. The [journal](journal.md) records landings. Keep measurements and review history in the relevant report and pending work in [task notes](tasks/).

For older task names, code comments and superseded choices, search the [historical record through 2026-12-13](archive/decisions-2026-12-13.md). Its entries describe different stages of the compiler.

- [Language and evaluation](#language-and-evaluation)
- [Ownership and references](#ownership-and-references)
- [Text and collections](#text-and-collections)
- [Tasks and workers](#tasks-and-workers)
- [Reactivity and components](#reactivity-and-components)
- [Compiler and runtime](#compiler-and-runtime)
- [Toolchain and distribution](#toolchain-and-distribution)

## Language and evaluation

### Generics with angle brackets

Owner, 2026-11-04. Fable and lead, 2026-11-15.

Use `<…>` for generic declarations and applications, leaving parentheses for calls. Whitespace **after** `<` makes it a comparison. Inside a generic list, `>` closes the list, so parenthesize a comparison there. The tokens `<=`, `>=` and `=>` stay whole. This lets the parser decide locally, even for nested applications. The formatter keeps the first argument beside `<` and uses commas across lines.

A [generic function type](../documentation/types/generics.md) can describe a parameter of a function declaration. A caller can supply a named generic function, an inferred lambda or another such parameter. This bounds the set of instantiations that native code must provide. Storing a function as an ordinary value requires a concrete signature.

### Required methods constrain type parameters

Fable, 2026-12-10.

A [structural type](../documentation/advanced/structural-typing.md) requiring a method can be named, composed and used as a generic constraint. A concrete type argument supplies the method. Converting a value to a data shape supplies no method implementation. Allowing that shape as an ordinary parameter would require bound methods on conversion or implicit generics. Methods used as values keep the explicit receiver in `Model.add`.

### Written declarations select behavior

Owner, 2026-11-07. Lead, 2026-11-15.

Two structurally compatible declarations can supply different methods, defaults or finalizers. Carry the written owner through signatures, substitutions and imports. A conditional joining alternatives with distinct behavior must retain the choice. Bind a finalizer when constructing its owner, since looking it up later by shape could release the wrong resource. A function adapter cannot take fields from under a destructor.

A partial application with `with` uses names in the visible signature. Resolve omitted arguments from the written declaration. If there is no such owner, require an explicit argument. See [function declarations](../documentation/functions/defining-functions.md).

### Exact declared effects

Owner, 2026-11-06. Callback and recursion refinements, 2026-12-06 to 2026-12-10.

Check a [function definition](../documentation/functions/defining-functions.md) against the errors that can actually escape, down to the variant. A declaration of a whole error family would force callers to handle impossible cases. Each mutation path must cover a real effect, though a parent path can cover a field. A function **value** with fewer effects can safely satisfy a broader constraint.

A receiver can handle errors explicitly declared by a callback parameter. Extra errors of a borrowed callback passed through a parameter without `throws` pass through the receiving function transparently. Include the effects of callbacks the call can run, including through variadics and cycles of calls. An unfinished summary in a cycle cannot prove absence of an effect.

### Evaluate the target before the value

Lead, 2026-11-25 and 2026-11-26.

Evaluate an assignment target once, including its checks. For a compound assignment, read its old value before evaluating the right side. A failed lookup in `rows[key][i] = value` therefore prevents evaluation of `value`. Only a final plain assignment to a [map](../documentation/collections/maps.md) entry may insert. An intermediate lookup or `counts[key] += 1` needs the existing entry. Inventing a default would give different results across engines.

Evaluate written arguments, fields and spreads once in source order, then omitted defaults in declaration order. Convert each template part to text as it is evaluated, so a later mutation cannot change an earlier part. An error leaves completed effects in place. A `throw` inside `do … catch` reaches its lexical handler.

### Resolve literals before choosing a union representation

Fable, 2026-12-11. Callback arguments, 2026-12-12.

- A list literal prefers the array alternative of an expected [union](../documentation/types/unions.md), then its sole collection alternative. Reject an ambiguous choice (`CL026`). Choosing the first canonical member could silently remove duplicates by constructing a set.
- A numeric literal keeps its type if accepted, otherwise it adapts to a single suitable member, with the usual range check. An expected `Unknown` supplies no context for a conditional. Its branches determine its type.
- The analyzer selects the member at a conversion. Engines convert and tag the value accordingly. Several members can share a machine representation, so a tag alone may still require a test on the payload. For an implicit argument such as the item a built-in gives its callback, use the built-in's signature.

A common field or method is available without narrowing when every alternative supports it. A common method dispatches to the actual alternative and exposes the union of possible results and effects. See [structural typing](../documentation/advanced/structural-typing.md).

### Allow an object beside an error type

Owner, 2026-12-13.

An error carries its own identity, so an ordinary object and an `Errors` value can be [distinguished](../documentation/types/unions.md#members-must-be-distinguishable) even when their fields overlap. Allow the same union in an annotation that [`Task.settled`](../documentation/advanced/concurrency.md#awaiting-several-tasks) produces. Otherwise extracting an inferred callback into a named function can make a valid program impossible to type.

### Field enumeration follows the static written type

Lead, 2026-11-16. Fable, 2026-12-11.

A declared object enumerates fields in declaration order. An anonymous type uses field names in UTF-16 order. This lets a projection control what its consumer sees even when two declarations share storage layout. An alias that supplies no fields inherits the original order.

Keep declared order in the type store and carry it through substitution and module interfaces. Printing, key operations and JSON must agree even across files. Changing an exported order invalidates readers. The runtime union tag identifies a representation and cannot recover a declaration. See [remaining cases in O34c](tasks/Complete%20static%20type%20field%20enumeration.md).

### Field sets share the representation of key sets

Types brief §3.9, 2026-11-05.

Use the same ordered tree for [Fields and Keys](../documentation/types/fields.md). Group boundaries and order determine the meaning of the bits, and the same tree drives selection and printing. JSON carries dotted flag names so data remains readable without the compiler's bit assignments.

### Only data has a text representation

Fable, 2026-12-11.

Reject direct printing or interpolation of a function, task, iterator, pointer, built-in owner or synchronization handle, including a union that can hold one. Inside a larger value print a marker such as `<Task>`. This avoids exposing runtime internals and lets generic formatters handle containers without a new constraint on every element type.

### Overflow checks belong to the build

Owner, 2026-11-02.

Check possible integer overflow by default during development and let it wrap by default in release builds. The [build option](../documentation/architecture/configuration.md) applies to the package being built. Explicit wrapping operations cover individual expressions. A second unchecked integer type would spread conversions through APIs.

A proof used to remove a safety check must hold under the selected arithmetic policy. Disabling overflow checks never licenses an invalid index or a division by zero. See [numbers](../documentation/values/numbers.md).

## Ownership and references

### Storage cost determines when a copy must be explicit

Owner, 2026-11-07. Lead, 2026-11-16 and 2026-11-25.

Apply the [ownership categories](../documentation/advanced/memory-management.md#copies-moves-unique-values-and-shared-handles) at every store, including returns, destructuring, captures and built-ins. An unbounded collection or recursive value can hide arbitrarily expensive work behind an assignment. A structure moves at a proven last use and otherwise needs explicit `copy`. Fixed inline storage inherits the category of its contents. Strings retain ordinary value semantics.

Unique ownership takes precedence throughout owned data. A task or resource with a destructor has one owner. References stop the traversal, and synchronization handles share their state. Error payloads must remain copyable data (`MEM005`). Reading a compile-time constant yields a fresh value, which can use read-only storage when immutable.

`copy` preserves the value's type. Keep item types invariant where widening would require a converting copy or admit invalid writes. A generic constraint can express a common requirement without rebuilding the collection.

### Only the analyzer decides a move

Lead, 2026-11-17 to 2026-12-01.

Use control-flow liveness over places. A textual last read can run again in a loop, be bypassed by an error, or precede a later read through an alias, closure or task. The engines consume the same move fact. They may share immutable storage when no change or destruction can expose the choice.

- Sibling reads in one construction can observe a source before its transfer. In `{ items, count = items.length }` either field can come first. Two transfers still conflict, and a sibling write counts as a use.
- A move invalidates references into the moved value. Reassigning the vacated local can give it a new owner. A partial move must leave every remaining field with exactly one destruction path.
- A conditional argument supplies a value of its own. Determine transfers from each reachable result, including a handler or loop exit. Treating the selected branch as a writable place would permit mutation through an expression that has no stable address.

See [last uses](../documentation/advanced/memory-management.md#last-uses-and-moves) and [resolved forms](resolved-forms.md).

### Who owns an argument

Fable, 2026-12-11.

The function type says who owns each parameter. The call records ownership per argument when binding it to that parameter. Engines and lifetime checks read this record. Inferring ownership from the supplied expression fails when a resource enters a task-bearing union or when a generic parameter is specialized.

Ordinary parameters borrow, including resources. Preserve the declared task-consuming contract through function values, adapters and generic substitution. A method's `self` always borrows, including in an unbound call. Reject a conversion that would change the contract. Whether a particular function keeps a value beyond a call is a separate fact of its declaration.

A built-in owns an argument it stores, returns or writes into memory. For example, `reduce` can return its initial accumulator on empty input. Borrowing that argument would leave the result without an owner. See [parameters](../documentation/advanced/memory-management.md#parameters-are-references).

### A held reference protects every place on the path

Lead, 2026-11-26. Fable, 2026-12-10.

From evaluation to use, a later operand cannot invalidate a held reference or replace anything it goes through. Otherwise JavaScript could use the old element while native code reloads the new one. Check the path through fields, indices and optional or union payloads. Updating an unrelated stable map entry can still be safe.

A changed argument must be reachable by the callee only through the parameter, including through callbacks and module values. Treat an unknown function from storage as potentially using any place that the compiler cannot prove local. A possibly absent lookup needs a presence check before a write, whether passed directly or bound by `use`. A module reference that can be invalidated stays within the declaring file's tracked top-level flow. See [reference checking](../documentation/advanced/reference-checking.md).

### Reference results carry their owner contract

Lead and reference review, 2026-11-16.

For [reference results](../documentation/advanced/owned-references.md#returning-a-reference), keep the data type for layout and a separate symbolic owner path in the callable interface. Equal structural types cannot establish that two results belong to the same collection. Preserve paths through substitution, imports, interface hashing and function values. A method's `self` denotes its first argument. Only infer freshness across a direct call when every reachable reference result is fresh.

### Mutating a member through a wider union parameter (2026-12-12)

A parameter cannot be replaced (`EFF006`), a variadic item cannot be replaced (`EFF016`), and the caller lends exclusive access (`REF013`). These rules let native code lend a projected view and write changed fields back on success or error. Preserve extra fields, check writable fields as for a plain parameter and skip absent optionals. JavaScript accessors expose only the selected fields so extra keys cannot identify another alternative.

Since 2026-12-13, a kept task can retain the view beyond the call, including a projected columnar row. A call known to return an independent task still writes back immediately. Keep the view and destination with the task and write back changes on completion, error or cancellation. See the [structural typing contract](../documentation/advanced/structural-typing.md) and [task representation](async.md#32-task-representation).

### Escaping closures own their captures

Lead and Fable, 2026-11-25 to 2026-12-10.

Borrow a frame only with positive proof that the closure stays inside it. Account for local functions the closure calls and their transitive captures. A local of a top-level block has the block's lifetime. An escaping function or a detached block must keep its own captures available even to those local functions.

A generic body can copy its parameter through a store or an escaping capture. Record that requirement at the transfer. When a generic function value gives no guarantee about copying, reject a noncopyable instantiation. See [closures](../documentation/advanced/memory-management.md#closures).

### C can freely duplicate the bytes it sees

Foreign-code decisions, 2026-12-06 and 2026-12-09.

Keep destruction in a Fa owner around a `CStruct`. Reject owning items in a `CArray` exposed by value to C, including nested arrays. Fa can own such arrays internally. A pointer passes an address, but reading a copy through it still requires a copyable referent. See [foreign code](../documentation/advanced/foreign-code.md).

## Text and collections

### Strings: UTF-16 semantics, UTF-8 storage

Owner and Fable, 2026-11-15. Lead, 2026-11-16.

Use UTF-16 code units for [string](../documentation/values/strings.md) length, indexing, search, slicing and ordering on every target and at compile time. JavaScript already exposes these positions. Counting graphemes for ordinary indexing would require segmentation, tie results to Unicode versions and make repeated length queries expensive. Use [explicit string operations](../documentation/operations/string.md) for graphemes and code points.

Native storage stays compact UTF-8 with a representation for lone surrogates. ASCII positions are byte offsets. Cached lengths and sparse offsets bound the work of indexing other strings. This keeps one storage format for file and C boundaries while allowing a slice to split a surrogate pair.

- A runtime string may contain a lone surrogate. A literal type must be well formed so the compiler can store it in UTF-8. [JSON](../documentation/operations/json.md) escapes lone units and restores them on parsing. UTF-8 output replaces each lone unit with U+FFFD.
- Preserve the byte order mark on decoding. Use separate strict and lossy functions so a function's error set stays fixed. Strict decoding identifies the first invalid byte. An external text operation without a decoding error replaces each maximal invalid subpart.
- Replacements are literal, including dollar signs. The search has no captures. Locale comparison is runtime-only because it depends on the host.

### Bytes and slice views have fixed extent

Fable and lead, 2026-11-15 and 2026-11-16.

[Bytes](../documentation/values/bytes.md) maps directly to a JavaScript typed array. Build variable-length data in a growing buffer before conversion. A mutable view of bytes or array items can change individual items. Resizing through it or assigning a replacement range would require defining how owners and other views change. Change the owner or reseat the reference instead. String items remain immutable.

### Key equality must find an inserted key again

Lead, 2026-11-17 and 2026-11-25.

[Sets](../documentation/collections/sets.md) use the complete item as key. Use a map for a separate key. Apply SameValueZero recursively to key comparisons, including through union payloads, and keep hashing consistent. Thus a NaN key can be found again. Ordinary equality and literal or static patterns retain IEEE behavior, so NaN never matches such a pattern.

### Reservation is a storage hint

Owner, 2026-11-03. Fable and lead, 2026-11-15.

`from(source, capacity = n)` asks for total capacity and `reserve(n)` asks for additional space. Neither truncates contents. Copies need only preserve the contents. A native map or set reserves both the index and entry storage, and a native string counts bytes. Targets that ignore the hint still evaluate its expression in order, including its effects and errors.

A reservation that can relocate items affects the whole collection. A stable collection can restrict that effect to capacity. [Inline arrays](../documentation/collections/inline-arrays.md) have a fixed bound and an initialized prefix, so a push that might exceed the bound must account for `CapacityError`.

### GrowingArray keeps stable segments

Fable for the owner, 2026-11-15.

Keep a segmented [GrowingArray](../documentation/collections/growing-collections.md) on native targets. An arbitrary number of arrays can live inside other values or tasks. Reserving a large address range per array would impose a limit at creation, exhaust mappings for small arrays and require a second design on wasm32. Shared stacks would assume nested lifetimes that tasks do not have. Segments let the array grow while existing elements stay in place.

### Relations and one-way links have different owners

Lead, 2026-11-16. [Pool links, option A](pool-links.md).

Keep ordinary stored references as [relations](../documentation/advanced/relations.md) with maintained reverse sides. The contextual `link` modifier selects a one-way edge to a whole element of a growing pool or array inside a complete owner. A collection chooses the unsigned index width. Exhaustion stops before publication, since widening could change the layout of every holder.

Copying or moving a [complete owner](../documentation/advanced/memory-management.md#complete-owners-of-links) preserves internal links, including cycles and shared children. A detached holder lacks the target storage needed to interpret its index. The same boundary applies to worker transport. Printing, equality and hashing skip links. JSON needs a data projection to avoid traversing a cyclic graph.

### Iterator chains are single-use

Lead, 2026-11-25 and 2026-12-09.

An adapter or consumer uses up its input iterator. Keep the chain in its frame so borrowed items cannot escape through a deferred traversal. Process each item through the chain before obtaining the next. Stop before asking for another item when a limit is full. `every`, `some` and `find` stop at the deciding entry, including on maps and sets. Extra visits are observable through callback effects and destruction.

## Tasks and workers

### Stop detached starts during module destruction

Lead, 2026-12-13.

A destructor can reach a detached start through an ordinary call, including one in another module. Only the running program knows whether cleanup has already begun. Once the first module value is being destroyed, waiting for another task cannot restore the values already released. Check at the [detached start](../documentation/advanced/concurrency.md) before its inputs are evaluated. This keeps local destructors free to start work during normal execution.

### One async declaration supports two calling modes

Lead, 2026-11-05. See [async instances](../documentation/advanced/concurrency.md#instances-of-an-async-function).

An awaited call can suspend its caller. A plain call uses the blocking instance where the target supports it. A function that only starts tasks can return without suspending, so inserting a wait at every async call would change when those tasks begin. Keep the distinction through generic functions, adapters and indirect calls.

### Make waits in started call arguments explicit

Fable, 2026-12-15. See [task creation](../documentation/advanced/concurrency.md#tasks).

In asynchronous execution, reject a `start` that selects a parameter default which can suspend. Binding happens before the body is scheduled. Silently using the blocking instance here could keep other ready tasks from running. Deferring the default would change the timing of side effects, errors and cancellation.

With a default of `await load()`, write `start f(await load())` to wait in the caller, or put the wait in the body to let the new task do the loading. Supplying `start f(42)` skips the default. Keep ordinary calls and explicit blocking execution under the existing [calling modes](#one-async-declaration-supports-two-calling-modes).

### The borrows of tasks follow the task

Fable, 2026-12-06 and 2026-12-11. See [tasks and references](../documentation/advanced/concurrency.md#tasks-and-references).

Bind written arguments and omitted defaults when creating the task. This puts a failure of a default at the `start` expression, where the caller can handle it and release earlier arguments. Only the body waits for its first turn.

A kept task borrows only the arguments its callee does not own. A task moved into another task carries its borrows with it. Track them through holders, results and requirements until the last possible user ends. Awaiting or cancelling a choice of two tasks proves neither one has ended. Returning an inner task can extend a borrow beyond the outer task.

A constant can live for the program. A computed temporary needs an owner that outlives every reader. Reject lending it when a returned task could still use it (`CONC018`). Moving a temporary into a consuming parameter already provides an owner.

### A detached task owns values

Fable, 2026-12-10 and 2026-12-11.

A [detached start](../documentation/advanced/concurrency.md#tasks) can outlive its starter. Store its arguments and captures under the ordinary ownership rules. Reject reference parameters and tasks that still need a local or requirement of the starter (`CONC017`). Reject a mutation that would silently affect only a private copy (`REF021`). A transferred unique value or a shared synchronization handle preserves the intended effect.

Module values accessed by name remain shared. A detached call passes no reactive source from an argument's original place. A kept call can retain the source while the argument remains lent.

### A loop over a shared module-level value keeps the thread

Fable, 2026-12-10.

Another task can change a module-level `mutable` or `state` value during a wait. Refuse lending such a place to a kept task or awaited async call at the caller, including through a method receiver. A copied value, a shared handle and a value accessible only to the top level do not create this conflict.

Suppress cooperative yields throughout a loop that must keep access to a shared collection, including nested loops. The analyzer marks the back-edges where tasks can interleave. Both engines use that answer, so facts about a live reference remain valid.

### Cancellation unwinds the cancelled task's scopes

Lead, 2026-11-25. Owner and Fable, 2026-12-10.

[Cancellation](../documentation/advanced/concurrency.md#cancelling-a-task) destroys owned values and cancels child tasks at a suspension point. The cancelled task skips its own handlers. Its waiter can catch `Cancelled`. Include that error unless the task is proven fresh and cannot have been cancelled. An absence of visible `cancel()` calls in the waiter says little about a task obtained from storage or another function.

On native targets a cancellation can occur while a task is running code that borrows another frame. Defer destruction of the running chain and its lenders until the chain stops. Freeing a lender during the call would invalidate live addresses. See the [executor design](async.md).

### Async scheduler: wakes before yields

Lead, after the B2 benchmarks.

Serve woken tasks before tasks that voluntarily yielded or exhausted their budget. With a single queue, a timer could wait behind every CPU-bound task. Give yielded tasks a guaranteed share when both queues have work, and check timers during a tick. See the [executor design](async.md).

### WorkerPool state must survive a restart

Lead, November 2026. Worker ownership review, 2026-12-06.

A [worker pool](../documentation/advanced/concurrency.md#3-worker-pools) keeps the initial state and copies it into each worker, including a replacement after timeout. Even a pool of one needs a copyable state. Shared handles retain their identity. A worker boundary otherwise requires an independent value or an exclusive transfer. References into the sender's live storage cannot cross it.

## Reactivity and components

### Use state, derived and watch

Owner, 2026-11-30 and 2026-12-10.

`state` introduces observable mutable storage. It is contextual so existing names such as `pool.state` still work. `derived` distinguishes a value computed from state from a compile-time computation. Keep both declarations out of namespaces. See [reactivity](../documentation/advanced/reactivity.md).

### Watch blocks run once on declaration and then per turn

Fable, 2026-12-10.

Run a new block immediately and include its initial effects in the declaring function. Later writes mark readers pending. Run pending blocks before an actual wait and at the end of entry code, a task or a test, including an error exit. Moving statements into a function must preserve the batch. An awaited call that returns without waiting introduces no extra flush. Disposing a pending block removes it. See [when watch blocks run](../documentation/advanced/reactivity.md#when-watch-blocks-run).

Owner, 2026-12-13. Keep observation of pending effects asynchronous. Code that needs to see them midway through a turn can use `await Task.yield()`, including in tests. A synchronous `flush()` would let an ordinary call run observers halfway through its caller's batch.

### A reactive source belongs to the place it observes

Fable, 2026-12-10 and 2026-12-11.

An address can be reused or change during growth. A field's source therefore belongs to the object. Moving the object carries the source, copying starts without observers, and replacing the object leaves the old subscriptions behind. To observe replacement, read the containing state. Free a source with its place, preserving any change a reader has yet to see.

- Reading an element depends on that element, even when the lookup fails. Creating it must notify readers of its absence. Track size separately.
- A reference or parameter carries the source of the place it designates. A variadic parameter uses a list whose children are the supplied arguments' sources. A plain argument captured by an observer is copied even when the parameter permits mutation.
- An observer reading a derived value it created follows that value's own reads on every run. This keeps dependencies current even when the derived value is cached and its defining frame ends.

### Observers must have a way to see a change

Owner, 2026-12-10.

Reject a derived value that depends on a noncopyable ordinary mutable local. Reassigning that local would leave the cache stale. Use an immutable binding or state. A watch block must read a collection element inside the block when an outside reference would silently capture a snapshot.

### Components separate elements from mounted instances

Owner and lead, 2026-12-02 and 2026-12-03. [Planned feature](tasks/Specify%20application%20startup.md).

An element describes what to create. Placing it twice creates two scopes, each with its own lifetime. A component reads live properties, can receive a mutable place from its parent and renders one root. A separate mount step allows creation during a build without running host effects. Collection identity determines which child instances survive an edit.

Choose the renderer by target at build time. Typed primitives have host implementations with a function per property. Static calls avoid a generic tagged value at every update and keep platform nodes outside Fa. This requires no general JavaScript binding. See the [component design](components.md) and [language proposal](../documentation/advanced/components.md).

## Compiler and runtime

### Replace the analyzer one responsibility at a time

Lead, 2026-11-25. Adopted direction, with progress tracked in the [task notes](tasks/).

Keep published facts stable while replacing their producers. The [analyzer audit](reviews/analyzer-size-2026-11-25.md) found that a complete rewrite would reproduce thousands of dependencies for little additional reduction. Remove the old implementation in the same series. Compare published results before and after each replacement.

- **Resolved forms.** A semantic choice common to compile time, JavaScript and LLVM belongs in the analyzer. Migrate one family to [resolved forms](resolved-forms.md) across all three engines together. Track remaining raw syntax readers with a check that only allows their number to fall. Adopt a Fa prelude with generated built-in identities to remove independent string dispatch.
- **Data layout.** Measure each table's access pattern and total memory before replacing it. Dense arrays suit frequent node lookups, while sparse tables can waste space if allocated per node. Move to a flat syntax tree last, once engines no longer depend on its shape. See the [analyzer data model](analyzer-data-model.md).
- **Build inputs.** Preserve the dependency of a compilation on files and static inputs it reads. Remove redundant published facts once all consumers use their replacement. A representation change alone must preserve behavior.

### Publish proofs across compilation units

Lead, 2026-11-04 and 2026-11-05.

[Parallel compilation](parallel-pipeline.md) must keep memory bounded. Publish claims in interfaces, combine whole-program facts, then generate a unit with the facts it needs. JavaScript package builds use the program's proofs too. Reanalyzing a unit can cost less than retaining every tree. Reuse an object only while the answers it consulted remain valid.

- **Dense maps.** Stable chunks protect references across growth. Allow entries to move only when no reference or iteration can observe it. A use in another unit can rule out the optimization.
- **Index proofs for fields.** A local initializer cannot prove an invariant about every later write. Account for all writers and invalidate facts at the affected path. Changing a narrowed payload preserves its tag only when the operation cannot replace the containing value.
- **Generic function tables per unit.** Let each unit request instances and reference shared symbols. Define tables and indices in the driver after all instance requests have been discovered. Independent discovery passes could disagree about table positions.

<a id="local-immutable-collections-on-the-stack-user-decision-2026-11-15"></a>

### Minimal representations and caller-owned results

Owner, 2026-11-03 and 2026-11-15. Native review, 2026-12-12.

Use read-only storage for immutable constants and bounded frame storage for eligible local collections. If lifetime or size is uncertain, prefer a heap allocation to building a value on the stack and copying it out. Keep smaller frame budgets where recursion cannot be ruled out. See [native memory management](../documentation/advanced/memory-management.md#native-and-webassembly).

Pass small results by value when the target can do so cheaply. Build larger fresh results directly in caller storage when possible. A local may use that storage only if **every successful exit returns that local**. Otherwise another branch can overwrite live data that still needs destruction. Error paths must clean up exactly the initialized parts.

### Native representation and optimization choices

Lead and native backend, November 2026.

- **Packed arrays** can store tagged variable-size payloads in sequence when all uses allow sequential decoding. **Compressed links** for recursive values require a proven common region and offsets that fit. Retain the general representation when the proof fails.
- **Fields never written after construction** can support specialized reads when all units agree. A missing writer or an assumption invalid under wrapping makes the proof unsafe.
- **Full LTO when it fits the memory budget.** Prefer full link-time optimization for release builds because cross-unit inlining can remove substantial code. Use ThinLTO above the memory budget. Keep ordinary objects for the development path.
- **Keep repeated call chains shared in synchronous release builds** (2026-12-13). A unit cannot see the other units that call its exports. Inlining a chain into each caller can make a single function dominate optimization time. Keep full LTO for whole-program analysis and [split native code generation afterwards](../benchmarks/results/2026-12-13-llvm-ir.md#isolating-the-changes).
- **No huge-page advice for the heap by default.** Measurements showed unpredictable system time under defragmentation. Require consistent gains before changing the default.

See the [LLVM design](compilation-with-llvm.md) and [whole-program facts](parallel-pipeline.md#whole-program-facts-in-builds-per-unit-2026-11-04).

### One feature set for every build

Build audit, 2026-12-06.

Keep the dependency features of a crate the same when selected alone and through the workspace. Cargo unifies features over the selected packages, so alternating between the two commands can otherwise rebuild the same dependencies. Check the resolved features after a dependency change. See the [analyzer manifest](../packages/analyzer/Cargo.toml).

### Tier 1 runtime in C, shipped as IR

LLVM backend milestones M1 and M2. Lazy loading, 2026-12-10.

Check in target-specific LLVM IR generated from the [C runtime](../packages/codegen-llvm/runtime/fa_runtime.c). Contributors can build the compiler without regenerating the runtime with Clang. Use bitcode to bring in what a small program reaches. Parsing and verifying the entire runtime dominated the fixed cost of small builds.

Use explicit error results on native and WebAssembly so handlers and destruction work without stack unwinding. The WebAssembly target uses a generated JavaScript loader and only the host functions imported by the module. Keep freestanding code independent of libc and report operations that need unavailable host services.

### An object cache for whole modules (perf/llvm-object-cache, 2026-12-01)

Revised 2026-12-06. Cache the result of emission from verified bitcode. A hit skips optimization and object generation. Linking still runs. Keep JIT objects and IR dumps outside this cache.

The key includes the module, target, resolved options, cache format, emission code and the identity of the LLVM binary actually loaded. Version numbers alone can identify different builds. Disable cross-process reuse when that identity is unavailable. Whole-module bitcode already captures changes in lowering. Unit and runtime caches need the broader backend fingerprint because they can hit before bitcode exists.

## Toolchain and distribution

### Interpreter scope and JIT for native tests

Owner, 2026-11-14.

Keep the interpreter for [compile-time evaluation](../documentation/advanced/metaprogramming.md). A runtime interpreter would add another implementation of I/O, tasks, workers and foreign calls. The default `fa run` compiles for Bun. Native runs and [native tests](../documentation/architecture/testing.md) can use LLVM's JIT in `fa-native` with the native lowering and no separate link step.

Compile a native test module once and isolate each test body in a child process. Retain the linked path where the JIT or process isolation is unavailable. This keeps a test's process state, failure or exit from leaking into another test.

### Compile-time execution has explicit inputs and bounds

Interpreter brief §12, 2026-11-06. Owner, 2026-12-12.

Check purity transitively and bound steps, calls, memory and type applications. Explicit continuation frames keep the evaluation limit independent of the host stack, including recursion through callbacks. Use the target's arithmetic. Resolve file inputs relative to the reading source within its permitted root.

Expose [configuration at compile time](../documentation/architecture/configuration.md#configuration-at-compile-time) through static namespaces in `std`. Package metadata belongs to the source file's package. Build, development and test options follow the root program's merged configuration. The command supplies one build start to all units, targets and helpers. Include static inputs a unit reads in its cache key. Calling the clock remains impure.

### Resolve dependencies for the whole workspace

Lead and tooling audit, 2026-11-17.

Use one [lockfile](../documentation/architecture/dependencies.md) per workspace and resolve one version per repository and major across its packages. Keep a locked version while it satisfies the ranges, except on update. Skip a mismatched Git tag with a warning during resolution and fail an explicit request for it. One bad tag should not block unrelated upgrades.

Path dependencies outside a workspace are locked by content. Inside a workspace they must name member packages. Reject cycles between packages because the resolver builds and caches each as a unit. The language server uses the same resolution as the CLI without rewriting the lockfile.

### Reload compatible modules during development

Development mode, tooling brief D43.

JavaScript imports cannot be redirected after loading. In development builds, route cross-module reads through a registry so a [hot reload](../documentation/architecture/hot-reloading.md) can replace a module while preserving compatible state. Restart with an explanation when the program shape changes. Keep the running program on a failed check. Native development uses cached compilation and a restart.

### Preserve observable behavior across targets

Owner, 2026-11-02. Lead, 2026-11-15 and 2026-11-17.

Use LLVM for native and WebAssembly output and JavaScript for Bun, Node and the web. Rust libraries use the [C interface](../documentation/advanced/foreign-code.md#using-rust-code). Keep JavaScript foreign calls on Bun. Separate Rust source and Deno targets are outside this design.

Build every declared target. If the LLVM backend is unavailable, `fa build` builds the other targets, reports the affected targets as failed and exits with 1. Reject unsupported foreign operations at build time. Browser programs have no command-line arguments and cannot rely on process exit for deadlock detection.

Use Fa's JSON error messages and positions across engines. On JavaScript the native host parser can handle success and a Fa scan can explain a failure. This keeps engine-specific wording out of user programs and tests.

### Diagnostics give one actionable fix per mistake

Lead, 2026-11-17 and 2026-12-09.

Use the [Rust registry](../packages/analyzer/src/diagnostics/codes/) for diagnostic codes. Explain the problem in the user's names and the documentation's vocabulary. Put related locations in notes, suppress cascades such as ownership errors on ill-typed stores and publish exact fixes as edits that `fa check --fix` can apply. See the [diagnostic style decisions](reviews/diagnostics-2026-11-17.md).

### Formatting must reach a fixed point in one pass

Formatter decisions and lead, through 2026-12-03.

Preserve comments and intentional multiline groups. Account for those groups when deciding whether enclosing brackets fit. Keep separators wherever the following line could continue the same expression. Refuse syntax errors so recovery guesses never become edits. Use the same formatter in the CLI and editor.

Use the `fa planned` fence for specified features the parser does not accept yet. This keeps [ordinary documentation examples](../documentation/README.md#formatting-code-examples) subject to the normal checks.

### A fixture's printed order follows from events

Fable, 2026-12-10.

Use a task completion, channel, lock or program exit to determine observable order. A timer can test a real wait or cancellation, but scheduling delays must never decide which expected line appears first. Exercise changed timer fixtures [under stalls](../scripts/stall-fixtures.sh) to expose races without replacing the real scheduler.

### Benchmark ports keep the source's integer widths

Lead, 2026-11-04 and 2026-11-16.

Compare [benchmark ports](../benchmarks/README.md) with the same data structure, field widths and construction and traversal passes. Disclose reservation differences and label alternative representations separately. Equal checksums alone can hide a different workload.

### Compiler distribution

Owner decision, 2026-12-13. Adopted for the first public alpha. [Linux x86-64 packaging](../scripts/packaging.md) and [installation](../documentation/getting-started/installation.md).

- **One public command.** Keep the existing split. `fa` invokes the private `fa-native` helper only when an operation needs the LLVM backend for `native`, `native-freestanding` or `wasm`. The native JIT and test isolation stay in `fa-native`.
- **LLVM 18.** Official builds link LLVM statically into `fa-native` (`FA_LLVM_LINK=static`). `fa` stays independent of LLVM so commands such as `version` and `check` avoid its startup cost. Contributors can still build without LLVM for JavaScript work.
- **One archive per host platform.** Add only `bin/` to the user's `PATH`. It contains only `fa`. Ship `fa-native`, a pinned Bun and the required LLVM tools (`ld.lld`, `wasm-ld`, `llvm-ar`, `llvm-objcopy`) as private executables under `libexec/`, with their license notices in the archive. Resolve the tools relative to the installed `fa` so moving the installation works independently of the build machine's LLVM prefix.
- **Host requirements.** Users need no separate Bun or LLVM installation. Document remaining system dependencies per platform, including the C compiler driver and system libraries used to link hosted native executables.
