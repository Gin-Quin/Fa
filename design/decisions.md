# Implementation decisions

Keep a decision here when a future contributor could reasonably choose differently without knowing **why** we chose this rule. Use a heading that states the choice under the relevant topic. Explain the reason briefly. Include the date and who decided when known. Revise an existing entry in place when the choice changes, preserving links to it.

[Language documentation](../documentation/README.md) defines the language. Link to it or to the [compiler architecture](compiler-architecture.md) and component designs for details. The entries here record the language and its observable behavior, which every engine of the compiler must respect.

Decisions about the internals of the previous implementation were removed on 2026-12-20 and remain in the repository history (commit `bdd0f5c22`).

- [Language and evaluation](#language-and-evaluation)
- [Ownership and references](#ownership-and-references)
- [Text and collections](#text-and-collections)
- [Tasks and workers](#tasks-and-workers)
- [Reactivity and components](#reactivity-and-components)
- [Compiler and runtime](#compiler-and-runtime)
- [Toolchain and distribution](#toolchain-and-distribution)

## Language and evaluation

### Make references between modules explicit

Owner, 2026-12-24.

Use [module paths](../documentation/architecture/modules.md#import-rules) directly or give them local names with `use`. Keep the file's own export name for recursion. A bare name resolves within the file and then in the prelude.

Adding `reports/format.fa` must leave a call to `root.format` in `reports/summary.fa` unchanged. Even neighbors need a path. A private `format` can coexist with `folder.format`, while an alias named `format` conflicts with another declaration in the same scope. This keeps private names independent across files and makes cross-file references visible to a reader without editor tooling. Moving a file can still change its logical folder.

### Generics with angle brackets

Owner, 2026-11-04. Fable and lead, 2026-11-15.

Use `<…>` for generic declarations and applications, leaving parentheses for calls. Whitespace **after** `<` makes it a comparison. Inside a generic list, `>` closes the list, so parenthesize a comparison there. The tokens `<=`, `>=` and `=>` stay whole. This lets the parser decide locally, even for nested applications. The formatter keeps the first argument beside `<` and uses commas across lines.

A [generic function type](../documentation/types/generics.md) can describe a parameter of a function declaration. A caller can supply a named generic function, an inferred lambda or another such parameter. This bounds the set of instantiations that native code must provide. Storing a function as an ordinary value requires a concrete signature.

### A condition limits an integer type

Owner, 2026-12-30. Details by the lead, 2026-12-31. This replaces `Integer<min = 1, max = 12>`.

Write `Integer where self is in 1..=12`. The same condition then serves in the type, in a guard and in a proof, and it can leave holes, as in `Integer where self != 0`.

- **The condition is a set of integers, not code.** It accepts only comparisons of `self` with constants, so the compiler always knows the set, compares two types by their values and adds nothing at run time. A call or a value of the running program would need a hidden check at each assignment.
- **A plain `where` after a result stays a precondition.** `function f = (n: Integer): Integer where n >= 0 => n` keeps its meaning. A limited result, optional or member of a union goes in parentheses.
- **There is one spelling.** The former bounds are an error that shows the new type. `Integer<1..=12>` was not added.
- **An explicit conversion needs one range.** `Month(value)` can fail with `ArithmeticError` and gives the interval in its message. Test a type with holes with `is`.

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
- The compiler selects the member once at a conversion. Every engine converts and tags the value accordingly. For an implicit argument such as the item a built-in gives its callback, use the built-in's signature.

A common field or method is available without narrowing when every alternative supports it. A common method dispatches to the actual alternative and exposes the union of possible results and effects. See [structural typing](../documentation/advanced/structural-typing.md).

### Allow an object beside an error type

Owner, 2026-12-13.

An error carries its own identity, so an ordinary object and an `Errors` value can be [distinguished](../documentation/types/unions.md#members-must-be-distinguishable) even when their fields overlap. Allow the same union in an annotation that [`Task.settled`](../documentation/advanced/concurrency.md#awaiting-several-tasks) produces. Otherwise extracting an inferred callback into a named function can make a valid program impossible to type.

### One operator tests a range, in place or stored

Owner, 2026-12-31.

Write `score is in 0..60` as `score is in passing`. Giving a name to a range then changes nothing else in the test. The rule was the opposite before: a range written in place was a pattern, tested with `is`, and `in` gave a warning.

A group of alternatives with a range takes `in` once, before the whole group. `is not in (45 | 48..=57)` negates every alternative. A branch of a `when` keeps its range alone, since the subject and the operator are written once above. See [matching a range](../documentation/values/ranges.md#matching-a-range).

### Field enumeration follows the static written type

Lead, 2026-11-16. Fable, 2026-12-11.

A declared object enumerates fields in declaration order. An anonymous type uses field names in UTF-16 order. This lets a projection control what its consumer sees even when two declarations share storage layout. An alias that supplies no fields inherits the original order.

Carry declared order through substitution and imports. Printing, key operations and JSON must agree even across files. The runtime union tag identifies a representation and cannot recover a declaration.

### Field sets share the representation of key sets

Types brief §3.9, 2026-11-05.

Use the same ordered tree for [Fields and Keys](../documentation/types/fields.md). Group boundaries and order determine the meaning of the bits, and the same tree drives selection and printing. JSON carries dotted flag names so data remains readable without the compiler's bit assignments.

### Only data has a text representation

Fable, 2026-12-11.

Reject direct printing or interpolation of a function, task, pointer, built-in owner or synchronization handle, including a union that can hold one. Inside a larger value print a marker such as `<Task>`. This avoids exposing runtime internals and lets generic formatters handle containers without a new constraint on every element type.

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

Use control-flow liveness over places. A textual last read can run again in a loop, be bypassed by an error, or precede a later read through an alias, closure or task. One place in the compiler decides each move, and every engine uses that decision without deciding a move itself. Engines may share immutable storage when no change or destruction can expose the choice.

- Sibling reads in one construction can observe a source before its transfer. In `{ items, count = items.length }` either field can come first. Two transfers still conflict, and a sibling write counts as a use.
- A move invalidates references into the moved value. Reassigning the vacated local can give it a new owner. A partial move must leave every remaining field with exactly one destruction path.
- A conditional argument supplies a value of its own. Determine transfers from each reachable result, including a handler or loop exit. Treating the selected branch as a writable place would permit mutation through an expression that has no stable address.

See [last uses](../documentation/advanced/memory-management.md#last-uses-and-moves).

### Who owns an argument

Fable, 2026-12-11.

The function type says who owns each parameter. Each argument takes the ownership of the parameter it binds to, and every engine and lifetime check follows that ownership. Inferring ownership from the supplied expression fails when a resource enters a task-bearing union or when a generic parameter is specialized.

Ordinary parameters borrow, including resources. Preserve the declared task-consuming contract through function values, adapters and generic substitution. A method's `self` always borrows, including in an unbound call. Reject a conversion that would change the contract. Whether a particular function keeps a value beyond a call is a separate fact of its declaration.

A built-in owns an argument it stores, returns or writes into memory. For example, `reduce` can return its initial accumulator on empty input. Borrowing that argument would leave the result without an owner. See [parameters](../documentation/advanced/memory-management.md#parameters-are-references).

### A held reference protects every place on the path

Lead, 2026-11-26. Fable, 2026-12-10.

From evaluation to use, a later operand cannot invalidate a held reference or replace anything it goes through. Otherwise JavaScript could use the old element while native code reloads the new one. Check the path through fields, indices and optional or union payloads. Updating an unrelated stable map entry can still be safe.

A changed argument must be reachable by the callee only through the parameter, including through callbacks and module values. Treat an unknown function from storage as potentially using any place that the compiler cannot prove local. A possibly absent lookup needs a presence check before a write, whether passed directly or bound by `use`. A module reference that can be invalidated stays within the declaring file's tracked top-level flow. See [reference checking](../documentation/advanced/reference-checking.md).

### Every name of a place follows the reference rules

Lead, 2026-12-25.

A `when … as` binding names the matched value in place, like a loop item or a `use`. An earlier version saved the value when the branch could change the subject. That hidden copy made the cost of a match depend on a write further down, and it duplicated structures without a `copy`. A flat value is still loaded, so a number stays what the pattern saw.

`?.` gives no place to alias. A reference that sometimes names nothing already exists for lookups. Testing the optional first costs one line and keeps the second case out of the checker. See [`use`](../documentation/advanced/reference-checking.md#use-and-mutable-use).

A callback can read a value that the callee changes by the same name, because every engine then reads the same storage. It cannot read one that the callee changes through an argument, which an engine may keep in a register or a copy. See [arguments that alias](../documentation/advanced/reference-checking.md#arguments-that-alias).

### Destroy the parts of a value in reverse order

Lead, 2026-12-25.

The fields of an object or a tuple follow the order of locals: the last declared goes first. A later field can depend on an earlier one, as a later local can. Items of a collection have no such dependency, so they go from the first to the last, in the order of their storage. See [destruction](../documentation/advanced/memory-management.md#lifetimes-and-destruction).

### Reference results carry their owner contract

Lead and reference review, 2026-11-16.

For [reference results](../documentation/advanced/owned-references.md#returning-a-reference), keep the data type and a separate symbolic owner path in the function's signature. Equal structural types cannot establish that two results belong to the same collection. Preserve paths through substitution, imports and function values. A method's `self` denotes its first argument. Only infer freshness across a direct call when every reachable reference result is fresh.

### Mutating a member through a wider union parameter (2026-12-12)

A parameter cannot be replaced (`EFF006`), a variadic item cannot be replaced (`EFF016`), and the caller lends exclusive access (`REF013`). These rules let native code lend a projected view and write changed fields back on success or error. Preserve extra fields, check writable fields as for a plain parameter and skip absent optionals. JavaScript accessors expose only the selected fields so extra keys cannot identify another alternative.

Since 2026-12-13, a kept task can retain the view beyond the call, including a projected columnar row. A call known to return an independent task still writes back immediately. Keep the view and destination with the task and write back changes on completion, error or cancellation. See the [structural typing contract](../documentation/advanced/structural-typing.md).

### Escaping closures own their captures

Lead and Fable, 2026-11-25 to 2026-12-10.

Borrow a frame only with positive proof that the closure stays inside it. Account for local functions the closure calls and their transitive captures. A local of a top-level block has the block's lifetime. An escaping function or a detached block must keep its own captures available even to those local functions.

A generic body can copy its parameter through a store or an escaping capture. Record that requirement at the transfer. When a generic function value gives no guarantee about copying, reject a noncopyable instantiation. See [closures](../documentation/advanced/memory-management.md#closures).

### C can freely duplicate the bytes it sees

Foreign-code decisions, 2026-12-06 and 2026-12-09.

Keep destruction in a Fa owner around a `CStruct`. Reject owning items in a `CArray` exposed by value to C, including nested arrays. Fa can own such arrays internally. A pointer passes an address, but reading a copy through it still requires a copyable referent. See [foreign code](../documentation/advanced/foreign-code.md).

### A call of C is an ordinary call

Decided by the lead on 2026-12-29, with the [design of foreign code](foreign-code.md).

- A C function is a function of the program without a body. The compiler learns nothing new about what a call reads, changes or destroys.
- C receives a function by its address and can call it later. Such a function uses no `mutable` value of a module: nothing in the code would show the change or the read.
- An ordinary file calls no C function, even one without a pointer. Its foreign file exports a function of Fa, where the trust in C stops.
- `none` is the null address in every optional of a value that has an address, not only in those of C. The rule is general, and each optional string takes 8 bytes less.
- Structures by value, `CArray`, values of Fa behind a pointer, `fa bind` and C libraries written in Fa come later. None of the next steps of level 7 needs them.

## Text and collections

### Strings: UTF-16 semantics, UTF-8 storage

Owner and Fable, 2026-11-15. Lead, 2026-11-16.

Use UTF-16 code units for [string](../documentation/values/strings.md) length, indexing, search, slicing and ordering on every target and at compile time. JavaScript already exposes these positions. Counting graphemes for ordinary indexing would require segmentation, tie results to Unicode versions and make repeated length queries expensive. Use [explicit string operations](../documentation/operations/string.md) for graphemes and code points.

Native storage stays compact UTF-8 with a representation for lone surrogates. ASCII positions are byte offsets. Cached lengths and sparse offsets bound the work of indexing other strings. This keeps one storage format for file and C boundaries while allowing a slice to split a surrogate pair.

- A runtime string may contain a lone surrogate. A literal type must be well formed so the compiler can store it in UTF-8. [JSON](../documentation/operations/json.md) escapes lone units and restores them on parsing. UTF-8 output replaces each lone unit with U+FFFD.
- Preserve the byte order mark on decoding. Use separate strict and lossy functions so a function's error set stays fixed. Strict decoding identifies the first invalid byte. An external text operation without a decoding error replaces each maximal invalid subpart.
- Replacements are literal, including dollar signs. The search has no captures. Locale comparison is runtime-only because it depends on the host.

### A closing quote alone on its line gives the margin of a text

Owner, 2027-01-02.

A [text of several lines](../documentation/values/strings.md#texts-of-several-lines) loses what stands before its closing quote, as in Swift and C#. Code that writes code no longer leaves the indentation of its function. A library function that removes the common indentation would run at each call, and a second kind of quote would be one more syntax to learn. The quotes give the margin and not the shortest line, so a text can start with indented lines and the reader sees what goes.

The parser applies the rule once, on the source: escapes, interpolated code and inserted values never count as indentation. A line without the whole margin is an error, because a guess would change a value silently.

### Bytes and slice views have fixed extent

Fable and lead, 2026-11-15 and 2026-11-16.

[Bytes](../documentation/values/bytes.md) maps directly to a JavaScript typed array. Build variable-length data in a growing buffer before conversion. A mutable view of bytes or array items can change individual items. Resizing through it or assigning a replacement range would require defining how owners and other views change. Change the owner or reseat the reference instead. String items remain immutable.

### Key equality must find an inserted key again

Lead, 2026-11-17 and 2026-11-25.

[Sets](../documentation/collections/sets.md) use the complete item as key. Use a map for a separate key. Apply SameValueZero recursively to key comparisons, including through union payloads, and keep hashing consistent. Thus a NaN key can be found again. Ordinary equality and literal or static patterns retain IEEE behavior, so NaN never matches such a pattern.

### Put NaNs last when sorting an array

Level 1 implementation, 2026-12-21.

Floating-point comparisons leave NaN unordered. To give [a stable sort](../conformance/level-1/array-methods/order.fa) the same result on every engine, order every number before every NaN. All NaNs tie. Positive and negative zero also tie, so their input order is preserved. Ordinary comparisons keep their IEEE behavior.

### Reservation is a storage hint

Owner, 2026-11-03. Fable and lead, 2026-11-15.

`from(source, capacity = n)` asks for total capacity and `reserve(n)` asks for additional space. Neither truncates contents. Copies need only preserve the contents. A native map or set reserves both the index and entry storage, and a native string counts bytes. Targets that ignore the hint still evaluate its expression in order, including its effects and errors.

A reservation that can relocate items affects the whole collection. A stable collection can restrict that effect to capacity. [Inline arrays](../documentation/collections/inline-arrays.md) have a fixed bound and an initialized prefix, so a push that might exceed the bound must account for `CapacityError`.

### GrowingArray keeps stable segments

Fable for the owner, 2026-11-15.

Keep a segmented [GrowingArray](../documentation/collections/growing-collections.md) on native targets. An arbitrary number of arrays can live inside other values or tasks. Reserving a large address range per array would impose a limit at creation, exhaust mappings for small arrays and require a second design on wasm32. Shared stacks would assume nested lifetimes that tasks do not have. Segments let the array grow while existing elements stay in place.

### A columnar is a pool of objects

Lead, 2026-12-31.

[`Columnar`](../documentation/collections/columnars.md) has the interface and the rules of `Pool`, and promises nothing but its layout. A program can then replace one by the other to measure, and only the native target has to store columns. JavaScript could keep each number in a typed array, at the cost of building an object each time a program needs a whole element.

Only objects can go into a columnar (`CL021`). Numbers, texts, tuples, optional values and unions have no fields that every element shares. A columnar of them would be a pool under a name that promises more.

`OrderedColumnar` waits until a program needs it. It moves its elements, so it shares nothing with a pool.

### A relation needs a reverse side only when its target can disappear

Lead, 2026-11-16 and 2026-12-30.

Every reference stored in a field is a [relation](../documentation/advanced/relations.md). The reverse side finds the fields to clear when an element is deleted. An element of a growing pool is never deleted, so a field that points at one can leave the reverse side out.

An earlier decision had a second kind of field, marked `link`, which each holder stored in its own data. A copy of a holder then had links without a target, so it was refused, and a whole analysis followed the owner of each value. The target collection also chose the width of its indices. The links now live [beside the collections](relations.md#the-links-live-beside-the-pool), and the rules of relations already say what a copy, a new collection and an equality do. One concept remains, without a keyword.

### An iterator ends where it is written

Lead, 2026-11-25, 2026-12-09 and 2026-12-29.

An iterator has no value and no type: its chain ends in the expression that starts it. The checker writes one loop for the chain, and the engines have nothing to learn. The previous compiler let a name, a field or a mutex hold an iterator. It then needed rules for a chain read twice, for callbacks that run later than they are written, and for the functions that could keep one. A name for a part of a chain can be allowed later without breaking a program.

Process each item through the chain before obtaining the next. Stop before asking for another item when a limit is full. `every`, `some` and `find` stop at the deciding entry, including on maps and sets. Extra visits are observable through callback effects and destruction.

### Build the items of a list with `if` and `for`

Owner, 2026-12-29.

An `if` without an `else` adds an item or nothing, and a `for` adds one at each round, in [every list literal](../documentation/collections/arrays.md#items-chosen-with-if-and-for). Trees of elements need both, and a rule for trees alone would be a special case. They take no mark: a list holds only items, and `- 2` is already a number there. Both forms were errors before, so no program changed meaning. `map` stays the way to transform a whole collection.

### Push several items and lists with `push`

Owner, 2027-01-02.

[`push`](../documentation/collections/arrays.md#adding-and-removing-items), and the `add` of pools, take several items and spread collections, as `push` does in JavaScript. A method of its own (`append`, `extend`) would be one more name for what a spread already says, and a variadic parameter already has the rules.

Lead, same day. The items go in after the last argument has run, so that the block of the array grows once. An argument that changes a collection spread before it would then change what is added: it is an error (`REF013`). The `add` of columnars follows the same rules, and a call that adds nothing is allowed, because `push(...others)` with an empty list is one too.

## Tasks and workers

### Stop detached starts during module destruction

Lead, 2026-12-13.

A destructor can reach a detached start through an ordinary call, including one in another module. Only the running program knows whether cleanup has already begun. Once the first module value is being destroyed, waiting for another task cannot restore the values already released. Check at the [detached start](../documentation/advanced/concurrency.md) before its inputs are evaluated. This keeps local destructors free to start work during normal execution.

### One async declaration supports two calling modes

Lead, 2026-11-05 and 2026-12-27. See [async functions](../documentation/advanced/concurrency.md#async-functions).

An awaited call can suspend its caller. A plain call blocks where the target supports it. A function that only starts tasks can return without suspending, so inserting a wait at every async call would change when those tasks begin. Keep the distinction through generic functions, adapters and indirect calls.

An async function has a single body in the IR, and blocking is a mode of the thread. Two bodies would double the code of every async function, and every function value would carry two entries.

### Make waits in started call arguments explicit

Fable, 2026-12-15. See [task creation](../documentation/advanced/concurrency.md#tasks).

In asynchronous execution, reject a `start` that selects a parameter default which can suspend. Binding happens before the body is scheduled. Silently using the blocking instance here could keep other ready tasks from running. Deferring the default would change the timing of side effects, errors and cancellation.

With a default of `await load()`, write `start f(await load())` to wait in the caller, or put the wait in the body to let the new task do the loading. Supplying `start f(42)` skips the default. Keep ordinary calls and explicit blocking execution under the existing [calling modes](#one-async-declaration-supports-two-calling-modes).

### The borrows of tasks follow the task

Fable, 2026-12-06 and 2026-12-11. See [tasks and references](../documentation/advanced/concurrency.md#tasks-and-references).

Bind written arguments and omitted defaults when creating the task. This puts a failure of a default at the `start` expression, where the caller can handle it and release earlier arguments. Only the body waits for its first turn.

A kept task borrows only the arguments its callee does not own. A task moved into another task carries its borrows with it. Track them through holders, results and requirements until the last possible user ends. Awaiting or cancelling a choice of two tasks proves neither one has ended. Returning an inner task can extend a borrow beyond the outer task.

A constant can live for the program. A computed temporary needs an owner that outlives every reader. Reject lending it when a returned task could still use it (`CONC018`). Moving a temporary into a consuming parameter already provides an owner.

Lead, 2026-12-27 and 2026-12-28:

- Two pending tasks can read the same place. When one of them changes it, the second start is refused (`REF013`), even if the turns would give a fixed order today. An `await` added later to a callee would change this order without any error. The module values that a task names itself are the exception, since each turn reads the current value.
- A literal gets no exception as an argument (`CONC018`). Otherwise the same call would be accepted or refused according to how its argument is written.
- An error of a `start` leaves the variables of the caller as they were and destroys the values made for the call. This is what an ordinary call does.
- A failure that a parameter does not declare crosses the callee and arrives where the function was given. A task has no call to cross, so a function that can fail is refused when a task could call it (`E-ERR-3`).

### Await a task where it stands

Lead, 2026-12-27.

`await holder.task` waits for the task in its place, then takes its outcome. Moving the task out first would leave the holder without a field during the wait, while other tasks run. A later use of the place is `MEM002`, as after a move. A borrowed loop variable or a borrowed parameter names the task of someone else, who will still destroy it, so awaiting it is refused.

### Only a fresh task changes its type

Lead, 2026-12-27.

A task writes its result for one type. Giving it another type takes a second task, which owns the first, waits for it and converts its outcome. This is right only for a task that nobody has cancelled or shared yet, so other tasks keep their type. An array never converts, because this would start one hidden task for each item.

### A detached task owns values

Fable, 2026-12-10 and 2026-12-11.

A [detached start](../documentation/advanced/concurrency.md#tasks) can outlive its starter. Store its arguments and captures under the ordinary ownership rules. Reject reference parameters and tasks that still need a local or requirement of the starter (`CONC017`). Reject a mutation that would silently affect only a private copy (`REF021`). A transferred unique value or a shared synchronization handle preserves the intended effect. A function given to a detached task has copied its captured numbers when it was created, like any function that is kept (lead, 2026-12-28).

Module values accessed by name remain shared. A detached call passes no reactive source from an argument's original place. A kept call can retain the source while the argument remains lent.

### A loop over a shared module-level value keeps the thread

Fable, 2026-12-10.

Another task can change a module-level `mutable` or `state` value during a wait. Refuse lending such a place to a kept task or awaited async call at the caller, including through a method receiver. A copied value, a shared handle and a value accessible only to the top level do not create this conflict.

Suppress cooperative yields throughout a loop that must keep access to a shared collection, including nested loops. The compiler decides once where tasks can interleave, and every engine uses that answer, so facts about a live reference remain valid.

A loop of the top level gives no turn either (lead, 2026-12-27). The top level reads module values freely between its waits, and a hidden turn in a loop would end its references without any visible `await`.

### Cancellation unwinds the cancelled task's scopes

Lead, 2026-11-25. Owner and Fable, 2026-12-10.

[Cancellation](../documentation/advanced/concurrency.md#cancelling-a-task) destroys owned values and cancels child tasks at a suspension point. The cancelled task skips its own handlers. Its waiter can catch `Cancelled`. Include that error unless the task is proven fresh and cannot have been cancelled. An absence of visible `cancel()` calls in the waiter says little about a task obtained from storage or another function.

On native targets a cancellation can occur while a task is running code that borrows another frame. Defer destruction of the running chain and its lenders until the chain stops. Freeing a lender during the call would invalidate live addresses.

### Async scheduler: wakes before yields

Lead, after the B2 benchmarks.

Serve woken tasks before tasks that voluntarily yielded or exhausted their budget. With a single queue, a timer could wait behind every CPU-bound task. Give yielded tasks a guaranteed share when both queues have work, and check timers during a tick. The share is one turn after 16 ready tasks, on every engine, so that a program prints the same lines everywhere (lead, 2026-12-27).

### A lock takes a function

Lead, 2026-12-30.

`mutex.lock((guard) => …)` gives the value to a function for the time of a call. The documentation had a guard object, which `lock()` returned and whose end released the lock. This object needed a reference inside a value that moves, and rules of its own to keep the protected value from leaving it. A parameter already has all these rules: it can be changed under a declared effect, and it can't be kept.

The end of a lock is also visible in the code, as the end of the function. With a guard, a program had to open a block to release a lock early.

### A worker is a type whose handle everyone can share

Design agreed with the owner, 2026-12-30. See [workers](../documentation/advanced/concurrency.md#2-workers).

`type Stock = Worker { … }` replaces the files `*.worker.fa`. Its handle is shared, so two shops can use one stock. The handle that `let` holds never changes: an action changes the worker, not its caller. This replaces a unique handle with a `stop()` and a `mutable` declaration.

An action keeps its turn while it waits. If the next one could start meanwhile, each `await` inside a worker would let its state change, which is what a worker protects from. A started action goes to its end for the same reason: a cancellation in the middle would leave half of its changes. The price is that workers which wait for each other never go on, so the compiler refuses their types.

There is no pool, no `stop()`, no limit of the queue and no time limit. The [design](threads.md#rejected) says why.

The owner relaxed this rule on 31 December 2026: a worker can wait for an older one, which it holds since its creation. The types can then form a cycle, and the instances never do. The first rule refused every chain and tree of nodes.

The owner confirmed the same day that the queue has no limit. `Semaphore` becomes a public type instead: a [permit taken before each action](../documentation/advanced/concurrency.md#limiting-the-calls) limits how many of them wait.

### An action shows its changes at its end

Implementation, 2026-12-30. Reported to the owner on 31 December 2026, who had no objection.

The observers of a worker see the fields together, when the action ends. Showing each change would let them see a state between two waits, and would cost a message each time. A field must hold a value compared as a whole. For a record or an array, the runtime would have to follow the changes of each part through the messages, or send all of it again.

A read never waits, so it can give an old value. The [documentation](../documentation/advanced/concurrency.md#observing-a-worker) promises one thing: after `await stock.reserve()`, the fields are at least as recent as this action.

## Reactivity and components

### Use state, derived and watch

Owner, 2026-11-30 and 2026-12-10.

`state` introduces observable mutable storage. It is contextual so existing names such as `pool.state` still work. `derived` distinguishes a value computed from state from a compile-time computation. Keep both declarations out of namespaces. See [reactivity](../documentation/advanced/reactivity.md).

### Watch blocks run once on declaration and then per turn

Fable, 2026-12-10.

Run a new block immediately and include its initial effects in the declaring function. Later writes mark readers pending. Run pending blocks before an actual wait and at the end of entry code, a task or a test, including an error exit. Moving statements into a function must preserve the batch. An awaited call that returns without waiting introduces no extra flush. Disposing a pending block removes it. See [when watch blocks run](../documentation/advanced/reactivity.md#when-watch-blocks-run).

Owner, 2026-12-13. Keep observation of pending effects asynchronous. Code that needs to see them midway through a turn can use `await Task.yield()`, including in tests. A synchronous `flush()` would let an ordinary call run observers halfway through its caller's batch.

### A reactive source belongs to the place it observes

Fable, 2026-12-10 and 2026-12-11. One source for each root: lead, 2026-12-28.

A source belongs to a variable or to a module value, and the parts of its value are paths from there. A `state` field is such a path, so an object keeps nothing for it: a move or a copy of the object has nothing to carry, and replacing the object changes the field like any write above it. An address could be reused, or change when a collection grows.

- Reading an element depends on that element, even when the lookup fails. Creating it must notify readers of its absence. Track size separately.
- A reference or parameter carries the source of the place it designates.
- A parameter that an observer reads is followed during the call, even when the caller gave a plain place. Copying it instead would make the same body give an old value or a new one depending on its caller.
- An observer reading a derived value it created follows that value's own reads on every run. This keeps dependencies current even when the derived value is cached and its defining frame ends.

### Observers must have a way to see a change

Owner, 2026-12-10.

Reject a derived value that depends on a noncopyable ordinary mutable local. Reassigning that local would leave the cache stale. Use an immutable binding or state. A watch block must read a collection element inside the block when an outside reference would silently capture a snapshot.

### Compare the results that cannot hold a collection

Lead, 2026-12-28.

A derived value wakes its readers when its new result differs from the previous one. Comparing two collections can cost as much as reading them, at a place where the code shows no cost. So only numbers, strings, Booleans, enumerations and unions of these are compared, and any other result counts as a change. An assignment to a state value follows the same rule.

### An observer reads places, so it cannot outlive them

Lead, 2026-12-28.

A block reads the local state values of its function where they are. Its subscription can leave the function, but these values cannot follow it, so this is an error (`REA006`). Moving them to a shared place would hide an allocation and a lifetime behind a `return`. Pass the state as a parameter, or keep it at the top of a module.

The same holds for a part of a place. A block kept after a call can follow an item, the value of an optional or an alternative of a union only when nothing takes this part away. Keeping the item alive for the block would show a value that the program has removed, and stopping the block in silence would hide the mistake. A block that reads the item itself takes the lookup into account, with its missing case.

A local function that leaves a block receives the place of each number that the block follows, as it does for a collection. The reader of `watch { console.log(count) }` expects the block to follow `count`, wherever this block is written.

### A task does not use a value that a block can change

Lead, 2026-12-28.

A pending block runs when the code waits, and a task can wait anywhere. If the block changes a value that the task uses, the function of the task sees one of its parameters change with nothing written in its code. So this is an error as long as both exist (`REF013`), whichever comes first and whichever function starts the task. The task takes a copy.

A value of a module that the function reads by its name stays possible: the function knows there that other code can change it, and checks it again after each wait.

### Refuse effects that run at the end of a scope without a trace

Lead, 2026-12-28.

The cleanup function of a `watch` block runs when the block ends, and a destructor when its value ends, often at the closing brace of a scope. A change of a module value there would end facts that the code around it relies on, with nothing written at this place. So a destructor changes no module value (`FFI011`). A cleanup function can change one only when its block is a statement of the top level, which ends with the program, or of a component: creating an instance counts as a change of every module value (`EFF003`).

### Components separate elements from mounted instances

Owner and lead, 2026-12-02 and 2026-12-03.

An element describes what to create. Placing it twice creates two scopes, each with its own lifetime. A component reads live properties, can receive a mutable place from its parent and renders one root. A separate mount step allows creation during a build without running host effects. Collection identity determines which child instances survive an edit.

Typed primitives have host implementations with a function per property. Static calls avoid a generic tagged value at every update and keep platform nodes outside Fa. This requires no general JavaScript binding. See the [component design](components.md) and [language proposal](../documentation/advanced/components.md).

### A component reports events, and its properties only compute

Lead, 2026-12-29.

The code of a property runs when the component reads it, any number of times or never. So it only computes, and so does a function property that gives a value. A function property that gives nothing is how a component reports an event. Its type can't name what the parent changes, so the compiler counts every module value and every place that a component declares as changed. The cost is a fact to check again after such a call, and a copy to loop over. Naming the changes in the type would bind a `Button` to one program.

A function that a component received holds the places of its parent. It can be called, given to an element or lent to a function, but not kept. No mark in the source says it.

### An element refers to its component and copies the rest

Lead, 2026-12-29.

What the component declares lives as long as its elements, so an element refers to it. An item of a loop or a local of a function can end first, so the element copies it when it is written, as a closure does. A reactive value declared in a block of the tree would need one more owner, and is refused: it can be declared in the component, or in a component of its own.

### An instance on a display is a task

Lead, 2026-12-29.

What a component declares lives in one call, which ends its observers and its resources in order. On a display, this call is a task that waits until the instance is removed. The ownership rules then need no exception for components, and the three engines share one implementation, written in Fa.

A list of elements is computed again as a whole and compared by the keys of its elements: the place in the source, and the item of each loop around it. Computing only the part that changed would do less after a change, for ranges of elements that grow inside each other. The keys also give an identity to the elements that a function or a `map` returns, so no list destroys its rows for the way it is written.

### A task of a component ends with it

Owner, 2026-12-29.

A `start` that nothing keeps belongs to the instance when the code of a component writes it. The task can change what the component declares, takes turns with the event handlers, and is cancelled when the instance is removed. The same line in a function outside the component starts a task that runs to its end, so the place of the function says how long the work lasts, and no word is added. See the [component design](components.md#5-implementation).

### A mutable property takes a place that lasts

Lead, 2026-12-29.

It takes a value of a component, a `state` value or a field of one. An element of a collection can be removed by an event while the component that edits it is on the display, and a write would then stop the program or change another row. The cost is a value and a function for the editor of a row.

### `keyedBy` gives a map

Lead, 2026-12-29.

A `for` over a `Map` already keeps its rows by key. An iterator of pairs would need the same rule a second time, for one method. A map also refuses two items with the same key, and is useful outside a tree.

### A signature leaves out the private values of other files

Lead, 2026-12-29.

`mutates` names the places that a caller can know. A private value of another file has no name there, and a word for "something in this file" would tell the reader nothing to act on. So the compiler counts the change without a declaration. The cost is one more thing that a signature does not say, and only the owner of the value is concerned by it.

### An assignment is a whole body

Lead, 2026-12-29.

`() => count += 1` is a function that gives nothing. The documentation used the form in every event handler, and the compiler refused it. An assignment is still not a value: a function with a written result refuses it, and `let` takes none.

### The children of an element are an ordinary list

Owner, 2026-12-29.

An element is written like an object, and its children like a list, in a property named `children`. A shorter form needs a mark that only trees use, such as a dash, brackets after the braces, a separator or tags. The explicit name has no rule to learn and is the same in a tree, a menu or a table. A shorter form can be added later without breaking a program. The [component design](components.md#34-children-are-an-ordinary-list) compares the forms.

### Choose what a component becomes

Owner and lead, 2026-12-29.

An application whose entry exports a component is displayed by the renderer of its target, and `package.fa` can name another one. The choice is made when the program is built, so the calls stay static. On iOS, UIKit is the default: its objects are created and changed like those of the DOM, where SwiftUI would follow the changes a second time.

A renderer implements every primitive of the vocabulary, with the closest equivalent when it has no exact one. A component written with it then works everywhere.

The code can also render a component to a value, such as the HTML of an email. Such a renderer is written in Fa, so it works on every target. See [the two kinds of renderers](components.md#314-a-component-can-be-rendered-to-a-value).

### Put the files of a renderer in the script of the page

Lead, 2026-12-29.

`fa build --target=web` writes one page and one script. The functions of `Text.dom.js` are in it, in a scope of their own, and the program calls them by their names. The compiler reads only the names that a file exports, at the start of its lines, so it needs no JavaScript parser and still refuses a file that lacks a function.

An event of the page runs as a task, until nothing is ready. The person then never sees half of a change, and two events never mix.

### Write the base components as a package

Owner and lead, 2026-12-29.

The base components are in `std.ui`, and each renderer that gives a value is a namespace with a `render` function: `std.html`, `std.plainText`, or the package of someone else. They are Fa files held by the compiler and treated as a dependency, so the language gains nothing. They are not in the prelude, since most applications have a `Button` of their own. See the [component design](components.md#315-the-base-components-are-a-package-in-fa).

## Compiler and runtime

### Incremental builds must agree with clean builds

Compiler architecture, 2026-12-24. Implementation, 2026-12-26.

An unchanged call can become invalid when a predicate in another file changes. Adding a missing module can make a previously invalid path resolve. Read the declarations again in every build and [reuse only function bodies](incremental-compilation.md#decisions), by file. Forget everything when a path appears or disappears, since a failed lookup can then succeed. Keep declaration identity independent of source offsets and allocation order so that an edit in one file preserves the identities in another.

The driver owns reuse across revisions. Keep the [stages](compiler-architecture.md#pipeline) independent of session state and use a fresh build as the reference for diagnostics and execution. [Module interfaces](incremental-compilation.md#what-crosses-a-module-boundary) include ownership and effects from level 3.

### Results are files named by what made them

Owner (the fastest possible work on Fa, tests kept in a continuous integration), 2027-01-02. The details are [technical choices](incremental-compilation.md#decisions-of-the-compiler-in-fa).

The compiler written in Fa keeps its results in a [cache](incremental-compilation.md#between-commands) that the next commands read: answers, records of files, native objects, executables and passed tests. A result is never invalidated, because its name holds everything that made it. There is no resident process, and nothing depends on a path, a date or a machine, so a continuous integration restores the same folder.

A test that passed is not run again by default. Anything uncertain runs: a test that can read something else than its code, and a check that meets a doubt.

<a id="local-immutable-collections-on-the-stack-user-decision-2026-11-15"></a>

### Minimal representations and caller-owned results

Owner, 2026-11-03 and 2026-11-15. Native review, 2026-12-12.

Use read-only storage for immutable constants and bounded frame storage for eligible local collections. If lifetime or size is uncertain, prefer a heap allocation to building a value on the stack and copying it out. Keep smaller frame budgets where recursion cannot be ruled out. See [native memory management](../documentation/advanced/memory-management.md#later-targets-and-features).

Pass small results by value when the target can do so cheaply. Build larger fresh results directly in caller storage when possible. A local may use that storage only if **every successful exit returns that local**. Otherwise another branch can overwrite live data that still needs destruction. Error paths must clean up exactly the initialized parts.

## Toolchain and distribution

### Compile-time execution has explicit inputs and bounds

Interpreter brief §12, 2026-11-06. Owner, 2026-12-12.

Check purity transitively and bound steps, calls, memory and type applications. The evaluation limit is independent of the host stack, including recursion through callbacks. Use the target's arithmetic. Resolve file inputs relative to the reading source within its permitted root.

Expose [configuration at compile time](../documentation/architecture/configuration.md#configuration-at-compile-time) through static namespaces in `std`. Package metadata belongs to the source file's package. Build, development and test options follow the root program's merged configuration. One build supplies the same build start to all its targets. A change to a static input that compilation reads must invalidate the compiled result. Calling the clock remains impure. See [compile-time evaluation](compile-time.md).

### Resolve dependencies for the whole workspace

Lead and tooling audit, 2026-11-17.

Use one [lockfile](../documentation/architecture/dependencies.md) per workspace and resolve one version per repository and major across its packages. Keep a locked version while it satisfies the ranges, except on update. Skip a mismatched Git tag with a warning during resolution and fail an explicit request for it. One bad tag should not block unrelated upgrades.

Path dependencies outside a workspace are locked by content. Inside a workspace they must name member packages. Reject cycles between packages because the resolver builds and caches each as a unit. Editor tooling uses the same resolution as the command line without rewriting the lockfile.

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

Keep diagnostic codes in one registry. Explain the problem in the user's names and the documentation's vocabulary. Put related locations in notes, suppress cascades such as ownership errors on ill-typed stores and publish exact fixes as edits that `fa check --fix` can apply.

### Formatting must reach a fixed point in one pass

Formatter decisions and lead, through 2026-12-03.

Preserve comments and intentional multiline groups. Account for those groups when deciding whether enclosing brackets fit. Keep separators wherever the following line could continue the same expression. Refuse syntax errors so recovery guesses never become edits. Use the same formatter in the CLI and editor.

Use the `fa planned` fence for specified features the parser does not accept yet. This keeps [ordinary documentation examples](../documentation/README.md#formatting-code-examples) subject to the normal checks.

### A fixture's printed order follows from events

Fable, 2026-12-10.

Use a task completion, channel, lock or program exit to determine observable order. A timer can test a real wait or cancellation, but scheduling delays must never decide which expected line appears first. Exercise changed timer fixtures under stalls to expose races without replacing the real scheduler.

### Compiler distribution

Owner decision, 2026-12-13. Adopted for the first public alpha. See [installation](../documentation/getting-started/installation.md).

- **One public command.** Users put only `fa` on their `PATH`. `fa` starts private tools only when an operation needs LLVM for `native`, `native-freestanding` or `wasm`. Since 2026-12-25 these are [the tools of LLVM itself](native-code.md#2-from-the-ir-to-a-program), stored beside Bun, and no longer a `fa-native` helper (decided by the lead).
- **Host requirements.** Users need no separate Bun or LLVM installation. Document remaining system dependencies per platform, including the C compiler driver and system libraries used to link hosted native executables.
