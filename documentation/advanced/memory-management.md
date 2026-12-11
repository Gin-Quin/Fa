# Memory management

Fa manages memory without a garbage collector on native and WebAssembly targets. Objects live inline, collections own their storage, and references name the places they designate. JavaScript has the same observable rules.

## Copies, moves, unique values and shared handles

Storing a value means initializing or replacing a local, a module value, a field or a collection element, returning an owned result, or putting a capture into an escaping closure. The same rules apply at every such site:

| Category | Storing a value read from a place | `copy value` |
| --- | --- | --- |
| Ordinary value | independent value semantics; the source remains usable | an independent value |
| Structure | move at a proven last use; otherwise `MEM004` | an independent deep copy, leaving the source usable |
| Unique value, or a value owning one | move; the source and its aliases become invalid | `MEM003`: cannot be copied |
| Synchronization handle | another handle to the same state | another handle to the same state |

Unique ownership takes precedence: an array of resources is unique, not a copyable collection. Shared handles are ownership boundaries: a `Mutex<Array<Integer>>` shares its state; copying its handle does not duplicate its array.

### Ordinary values

Numbers, booleans, `none`, ranges, enumerations, flags, strings, and nonrecursive objects, tuples, optionals, unions, `CArray` and `InlineArray` values containing only ordinary data have value semantics. Assignment leaves both values usable. Strings are ordinary values: a string is an immutable sequence; `+=` replaces a variable's value, and never changes another string.

```fa
mutable person = { name = "Ana", age = 20 }
let previous = person
person.name = "Bao"
console.log(previous.name, person.name) -- Ana Bao
```

Function values copy their callable handle and may retain an immutable environment; this does not duplicate the structures already captured at creation. Captures themselves follow the [closure storage rules](#closures).

An object whose only non-scalar fields are strings is ordinary. `String` never requires `copy`. The native cost of storing a long string is specified in the implementation notes of this page and of [strings](/values/strings).

### Structures

A **structure** is an unbounded collection, a value of a recursive type, or any value owning either transitively through fields, tuples, optionals or unions. Its owned data can grow without a bound given by the type, so it is never copied silently: its last use moves, and otherwise keeping two owners needs `copy` (`MEM004`). This category excludes scalars, strings, ranges, enumerations, flags, and nonrecursive objects, tuples, optionals and unions made only of those. Unique ownership still takes precedence; references borrow and shared handles keep identity rather than duplicating their payload.

The unbounded collection types are `Bytes`, `Array`, `GrowingArray`, `Set`, `GrowingSet`, `Map`, `GrowingMap`, `Pool`, `GrowingPool`, `Columnar`, `GrowingColumnar` and `OrderedColumnar`. This includes tables represented by maps or columnars, and a relation collection when materialized as an owned value. A relation field itself is a link, not an owned copy of its targets.

An object owns a structure when one of its data fields is a collection, a recursive value, or owns one transitively. Tuples, optionals and unions own the structures in their items or alternatives; named-union payloads follow the same rule. A union is copyable only if every remaining alternative is copyable. Narrowing to a particular alternative uses that alternative's category. A fixed inline `CArray` or bounded `InlineArray` owns its initialized items; fixed inline storage alone does not make it a structure. An `InlineArray` of ordinary items is ordinary; structure or unique items propagate their category. Copying synchronization handles inside one preserves their shared state. See [inline arrays](/collections/inline-arrays#ownership-and-values). References and shared handles stop this traversal: a reference borrows its target, a synchronization handle shares its state.

```fa
mutable original = { items = [1, 2] }
mutable duplicate = copy original
duplicate.items.push(3)
console.log(original.items, duplicate.items) -- [1, 2] [1, 2, 3]
```

```fa
let pair = ([1, 2], 3)
let duplicatePair = copy pair
let optional: Array<Integer>? = [4]
let duplicateOptional = copy optional
let choice: Array<Integer> | String = [5]
let duplicateChoice = copy choice
console.log(pair, duplicatePair, optional, duplicateOptional, choice, duplicateChoice)
```

`Bytes` is a collection because its items can be changed in place:

```fa
mutable bytes = "hello".toUtf8()
mutable duplicate = copy bytes
duplicate[0] = 72
console.log(bytes[0], duplicate[0]) -- 104 72
```

The open `Error` type is conservatively a structure, never unique: a last use moves it, and keeping both values needs `copy` (`MEM004`). A concrete error member uses its payload's category, which the language requires never to be unique (`MEM005`; the analyzer does not check every declaration yet). See [errors](/values/errors#declaring-error-types).

A copy preserves contents, not spare capacity. Reserve the destination separately if it needs more room.

### Explicit `copy`

`copy expression` evaluates its operand once and produces a fresh, independent value of the operand's type. An expected type can narrow the stored result, as for any assignment. It is a value, never an assignable place or an alias. An explicit expected-type projection, such as `function data = (resource: Resource): Plain => copy resource`, copies only the copyable plain data fields; it does not duplicate the resource or its destructor. A retained unique field still makes that projection illegal. It recursively copies owned data, including collections and recursive children; shared handles remain shared. It accepts ordinary values too. It cannot duplicate a Task, a resource or any owned composite containing one (`MEM003`).

Access, indexing and calls bind more tightly than `copy`; arithmetic binds less tightly: `copy source.items + other` means `(copy source.items) + other`. Parenthesize a larger operand: `copy (left ?? right)`. `copy` is reserved, like `await`: `copy(x)` copies the parenthesized expression, `copy [1, 2]` and `copy[0]` copy array literals, and `copy -x` copies the negated value. Whitespace does not change its meaning; a newline may follow it. A variable, parameter, function or type cannot be named `copy` (`E-LEX-3`: “`copy` is reserved: it copies a value (`copy items`); choose another name”). After a dot it is accepted as a member name, just like `await`: `object.copy(value)` calls that member.

```fa
function duplicate = <Item>(value: Item): Item => copy value
let source = [1, 2]
let independent = duplicate(source)
console.log(source, independent)
```

Generic bodies infer copy conditions on their type parameters. They are checked at each concrete instantiation, including imports, wrappers and permitted function-valued callbacks. No `Copyable` bound is written. `duplicate<Integer>` and `duplicate<Array<Integer>>` work; `duplicate<Task<Integer>>` and a resource instantiation fail with `MEM003`. Returning a borrowed generic parameter without `copy` requires an ordinary instantiation; a structure instantiation fails with `MEM004`. Merely reading or borrowing a generic parameter imposes no copy requirement on a generic function. A call through a value of a generic function type (`transform: <Value>(value: Value) => Value`) is different: the function behind it is not known where it is called, and its type promises nothing about copies, so a generic function type can't be instantiated with a type that can't be copied (`MEM003`), even when the function given only reads. Give the parameter a function type without generic parameters (`(value: Resource) => Integer`) to pass such a value. The condition belongs to the declaration: a generic type whose method copies its `Item` (`function take = (self): Item => self.item`) can't be instantiated with a type that can't be copied, even where that method is never called.

### Last uses and moves

A move transfers ownership without duplicating the owned data. The last use of an owner is the last use of its parts: reading a structure field from an owner with no later use transfers that field and destroys unused siblings. Patterns (`when` and destructuring) over structures use exactly the same rules as field reads in that storage or borrowing position. The old place and every reference into it become invalid, including `use` aliases, aliases of fields or elements, and captures that still read it. Reading, writing, passing, indexing, calling a method, testing or capturing that old value counts as using it. Reading any field of a moved whole object is a use of that object.

```fa
function build = (): Array<Integer> => {
	let values = [1, 2]
	let result = values -- last use: moves the array
	result
}
console.log(build())
```

Last use is a control-flow property, not the last textual occurrence. Mutually exclusive branches can each transfer the same owner if no later path uses it. Loop back edges count: moving an outer value on one iteration cannot leave the next iteration using it. A replacement can consume the previous value and install the new one (`values = copy values` is an explicit copy; `head = Link { next = head }` can transfer the old root). A failed operation follows the failure edge with the ownership state at that evaluation point; a lexical `catch` does not restore a moved value.

```fa
function choose = (flag: Boolean): Array<Integer> => {
	let values = [1]
	if flag { values } else { values }
}
console.log(choose(true), choose(false))
```

Code that runs later reads a value when it runs, not where it is written: a function value that escapes or is used as a value, a started block or call (with its arguments), a `watch` body, and any function reading a module-level value keep what they read in use while they are live. A later copy of that value is a copy, never a move.

The compiler must prove exclusive ownership. A borrowed parameter, a `use` alias, an iteration variable, an indexed element of a collection that stays live, or an imported module value cannot silently surrender its owner's storage. Use `copy` to obtain independent copyable data; use `take` to remove an element with ownership. The fields of a last-use data record, fresh or already bound, may transfer while its unused fields are destroyed. A resource's fields cannot move out from under `destroy`: transfer the whole resource, or explicitly copy a copyable data field.

#### Partial field moves

A move invalidates exactly the moved path. A field path can contain fields of fields and known tuple positions, in a local or temporary that the code owns. After a field moves, its siblings remain usable; the moved field and references into it are invalid. Passing, copying, storing or returning the owner as a whole is `MEM002` until the missing field is assigned again. The diagnostic names the moved path and the line of its move, and suggests `copy` at that move or replacing the field before the whole use.

```fa
mutable holder = { nested = { items = [1], count = 2 }, pair = ([3], 4) }
let items = holder.nested.items
let tupleItems = holder.pair[0] -- a tuple position, not a collection lookup
console.log(holder.nested.count, holder.pair[1], items, tupleItems)
holder.nested.items = [5]
holder.pair[0] = [6]
console.log(holder) -- every field is initialized again
```

A temporary can give up a field too. An indexed collection element transfers only when removed by an owning operation, or when the whole collection is at its last use:

```fa
type Holder = { items: Array<Integer>, count: Integer }
function make = (): Holder => Holder { items = [1], count = 2 }
let items = make().items -- transfers from the temporary, destroys unused siblings
let matrix = [[1], [2]]
let first = matrix[0] -- consumes the collection's last use; remaining items are destroyed
console.log(items, first)
```

A whole use before restoring a moved field is invalid:

```fa
mutable holder = { items = [1], count = 2 }
let items = holder.items
console.log(holder.count, items) -- siblings remain valid
console.log(holder) -- error: MEM002: holder.items moved on line 2
-- Fix: write `copy holder.items` at the move, or assign holder.items before this whole use.
```

A conditional partial move invalidates the same field on paths where it happened. After joining the branches, a whole use is invalid until the field is definitely initialized on every path; sibling reads still work:

```fa
function invalid = (take: Boolean) => {
	mutable holder = { items = [1], count = 2 }
	if take {
		let items = holder.items
		console.log(items)
	}
	console.log(holder.count)
	console.log(holder) -- error: MEM002: holder.items may have moved in the branch
	-- Fix: copy at the branch's move, or assign holder.items after the branch.
}
```

A partial move never leaves a hole through a collection index or key while that collection stays live. Use `take` to remove the item, or `copy` to keep both:

```fa
mutable matrix = [[1], [2]]
let row = matrix[0] -- error: MEM004: use `copy matrix[0]` or `matrix.take(0)`
console.log(matrix, row)
mutable rows: Map<String, Array<Integer>> = [("one", [1])]
let entry = rows.get("one") -- error: MEM004: use `copy rows.get("one")` or `rows.take("one")`
console.log(rows, entry)
```

A `use` reference cannot give away the value it borrows, even when its target is a local:

```fa
mutable holder = { items = [1], count = 2 }
use borrowed = holder
let items = borrowed.items -- error: MEM004: write `copy borrowed.items`
console.log(holder.count, items)
```

A borrowed parameter cannot transfer a field either:

```fa
function extract = (holder: { items: Array<Integer> }): Array<Integer> => holder.items -- error: MEM004
-- Fix: return `copy holder.items`, or return a reference naming the caller's owner.
```

A resource stays whole for its destructor, including at its last explicit use:

```fa
-- Held.foreign.fa
type Held = { items: Array<Integer>, function destroy = (self) => {} }
let held = Held { items = [1] }
let items = held.items -- error: MEM004: write `copy held.items`; destroy still owns this field
console.log(items)
```

A unique resource field cannot be copied as a fix (`MEM003`); transfer its complete resource owner instead. These limits apply equally to pattern bindings. A conditional whole move and a conditional partial move use the same flow rule.

### Unique values

A `Task`, a type declaring `destroy` (a resource), and every composite owning one are unique. Built-in lifetime owners are unique too; the only shared identity types are the synchronization handles listed below. Except for the Task-consuming contract below, its parameter borrows; it has no counted shared-owner exception. Assignment transfers ownership; using the old owner is `MEM002`. Like any operation that invalidates, the move invalidates the references into the value (`REF001`) and is refused while a loop iterates over it (`REF012`). A unique value also can't move while code that runs later still reads it: a started block or call not awaited yet (`REF013`), a `watch` block or a `derived` value that reads the moved place and may still run (its scope is open, or it was given to a subscription), a function reading a module-level value (`MEM002`); a function used as a value is checked where it runs (`MEM002` at a call after the move). A copyable value is copied there instead. `copy` is `MEM003`. A second resource requires a new instance, such as `open`, `create` or a constructor.

| Built-in value | Category and lifetime |
| --- | --- |
| `Task<Result>` (with its declared errors) | unique; await/Task-consuming calls consume its owner; cancellation ends its computation; executor-local |
| Worker handle of a `*.worker.fa` type | unique; `stop()` or scope exit ends the worker |
| `WorkerPool<Worker>` | unique; `shutdown()` or scope exit ends its pool |
| `std.net.TcpListener` | unique; `close()` or destruction ends the listener |
| `std.net.TcpStream` | unique; `close()` or destruction ends the socket |
| `Guard<Value>` returned by Mutex locking | unique; destruction ends the lock acquisition |
| `Subscription` | unique; `stop()` or scope exit ends the subscription |
| `Mutex<Value>`, `Channel<Value>`, `AtomicInteger`, `AtomicBoolean` | shared synchronization handles; copies retain the same identity |

Any further built-in lifetime owner, including a library server resource with close/stop/dispose, follows the unique rule; the explicit synchronization handles retain their sharing contract. A method name alone does not make an ordinary user type unique: its `destroy` does. Foreign `Pointer` and `CString` are addresses, not automatic allocation owners; foreign code wraps an owned C lifetime in a resource with `destroy`.

To make a unique handle available to several users, put its one owner behind a common Mutex or communicate through a Channel to the task that owns it. Copying the handle itself cannot create another owner.

```fa
let task = start do { 42 }
let owner = task -- transfers the task
console.log(await owner)
```

A unique value is taken only from a place its taker owns, written as a name or as a chain of its fields (parentheses included): that place gives the value up, and using it afterwards is `MEM002` until a `mutable` local is assigned again as a whole (`held = none`), which destroys nothing: the moved value has its new owner. Anything else that designates storage is refused with `MEM002`: an item of a collection, or what a call returns `in` a collection, leaves no hole, so take it out with an owning removal (`take(index)` or `pop()` of an array, `take(key)` of a map, `take(value)` of a set); an owned place reached through a conditional target or an optional chain is taken where it is written directly. A function never takes a value declared outside it: a module-level value, which every call would see, or a local of the code around it, which a local function, a lambda, a started block or a reactive body captures (that code still owns it, and the function may run again); `take` it from a collection, take it where it is declared, or pass it as an argument. The stores checked are the value of a `let` or a `mutable`, of an assignment, of a `return` or a function's result, of a default value, an item given to `push` or `add`, a value sent through a `Channel` (`send`, `trySend`), an argument its callee consumes, and each field or item of an object, array or tuple literal. A spread (`[...rows]`, `{ ...holder }`, `consume(...rows)` into a function's variadic parameter), a built-in that builds a new collection out of the items of its source (`Array.from` and the other `from` conversions, `filter`, `sort`, `reverse`, set algebra, an iterator's `toArray` and the value its `find` returns, except of the values a `map` makes, which they take), each binding of a `let` or `mutable` pattern and the rest of any pattern copy what they hold, as `copy` does: a unique value there is `MEM003` (an object spread copies the data fields, never `destroy`). Move the whole value instead, or take the part where it is written directly (`let handle = holder.handle`). The bindings of a `for` or `when` pattern borrow, like a loop variable: nothing is taken from them.

```fa
type Holder = { tasks: Array<Task<Integer>> }
function taken = (flag: Boolean): Integer => {
	mutable rows = [[start do { 1 }]]
	let holder = Holder { tasks = [start do { 2 }] }
	let item = rows[0] -- error: MEM002: take it out with `rows.take(index)` or `rows.pop()`
	let branched = (if flag { holder } else { Holder { tasks = [] } }).tasks -- error: MEM002
	let direct = if flag { holder.tasks } else { [] } -- takes `holder.tasks`
	let popped = rows.pop() ?? [] -- an owning removal
	direct.length + popped.length
}
```

Resource parameters borrow. The callee never finalizes the caller's resource, even if it contains a Task. It may read it repeatedly or mutate it under a declared effect; it cannot return it as an owned result, store it in another owner or move one of its unique fields. Task parameters are the exception to the ordinary borrowed-parameter rule: a Task, or a plain composite owning one, is transferred to its callee and consumed there. That transfer stops at a resource or shared-handle boundary. An argument converted to the type of such a parameter (a resource given to `Task<T> | Resource`, to its optional, to a variadic parameter of it) is stored into it, as into a `let` of that type: a resource moves in, so a later use of its place is `MEM002`, and a borrowed parameter, a loop variable or an item can't be given there (`MEM002`). A built-in that lends its items to a callback (`some`, `every`, `find`, `filter`, `map`, `deleteWhere`, `sort`, the items of `reduce`, the methods of an `Iterator`) gives it borrowed parameters, a Task included: the callback reads the item where its collection keeps it, and storing, returning or giving away a unique item there is `MEM002` (a copyable one is copied). A function given as a value keeps who owns each argument: a function whose parameter owns its argument can't be given where the expected parameter borrows it (the callback of a lending built-in, `(value: Resource) => Void`), nor a function whose parameter borrows (a generic parameter, a type holding no task) where the expected one owns it (`E-TYPE-1`); give a lambda that calls it. A type argument never changes who owns a parameter: one declared with a type parameter borrows in every instance, so the callback `(value: Item) => Void` of `apply<Task<Integer> | Resource>` and the instance `hold<Task<Integer> | Resource>` borrow their argument (a written alias of a function type, `Callback<Task<Integer> | Resource>`, is only a name for its type). `reduce` gives its callback the accumulator, which it owns, and consumes its initial value (over no item, it returns it): a local given there moves into the call, and a borrowed parameter or an element of a collection can't be given (`MEM002`). A call takes its arguments in written order, and a function it runs (a lambda written as an argument, a local function given to it or the one it calls) runs inside it, after it evaluated and took every argument: reading there what the call took (an argument it consumes, or what an argument's evaluation took, as in `identity(pair)`), whole or a field of it, directly or through a local function it calls, is `MEM002`, whatever the positions (`run(() => pair.resource.value, pair)`, `reduce`'s callback reading its initial value); read what it needs before the call (`let`). A destructured parameter is owned or borrowed as a whole: the bindings of a consumed parameter's pattern own their parts (each moves at its last use, and the function drops what the pattern doesn't bind), and the bindings of a borrowed parameter's pattern borrow theirs, like the parameter (its rest is a copy).

```fa
-- Held.foreign.fa: only foreign files may declare destroy.
type Held = { value: Integer, function destroy = (self) => {} }
function read = (held: Held): Integer => held.value
let first = Held { value = 1 }
let second = Held { value = 2 } -- a new resource, not a copy
console.log(read(first), read(first), read(second)) -- parameters only borrow
```

An implicit function adapter cannot copy a resource result into a plain data result. Write the projection and any required `copy` visibly in the source function. A borrowed structural view can read fields for the duration of a call; it does not remove the resource's destructor.

### Shared handles

`Mutex`, `AtomicInteger`, `AtomicBoolean` and `Channel` handles share identity: assignment or `copy` gives access to the same state. An object, tuple, optional or union containing only ordinary values and these handles has ordinary value semantics: its data copies as values and its handles keep their identity. An explicit copy of a composite containing both a handle and a structure duplicates its owned data independently and retains the handle; keeping both composites requires `copy`. Sharing a handle does not authorize an unprotected borrow of its payload.

```fa
use { Mutex } = std.concurrency
mutable mutex = Mutex { value = 1 }
mutable same = mutex
-- Both names designate the same protected value.
```

## Objects are stored inline

An object lives in its function frame, in a parent field or in a collection slot. It has no separate allocation. Heap storage belongs to collections, recursive values, task frames, escaping environments and shared handles. The physical choice of frame, static or heap storage does not change ownership.

### Recursive types

An object cannot contain itself directly: its size would be infinite. Recursion through a union or optional is allowed; the compiler supplies the indirection. Each value owns its children; use a pool and [relations](/advanced/relations) for a graph with shared nodes.

```fa
type Node = { value: Integer, next: Node? }
type Tree = Union {
	Leaf = { value: Integer }
	Branch = { left: Tree, right: Tree }
}
```

A recursive value is a structure even when its leaves contain only ordinary data. Building and consuming a list use moves, including when assignment replaces the variable being read:

```fa
type List = { head: Integer, tail: List? }
mutable list: List? = none
for head in 0..3 {
	list = List { head = head, tail = list } -- moves the old root into tail
}
mutable cursor = list -- last use transfers the list
while cursor is not none {
	console.log(cursor.head)
	cursor = cursor.tail -- moves the child; drops the rest of the old root
}
```

To walk without consuming, use a reseatable reference:

```fa
type List = { head: Integer, tail: List? }
let list = List { head = 1, tail = List { head = 2, tail = none } }
mutable use cursor: List? = list
while cursor is not none {
	console.log(cursor.head)
	reuse cursor = cursor.tail
}
console.log(list.head) -- the owner is still usable
```

Keeping a child as a second owner while reading that same child again requires `copy`; a reference needs `use`. Reading only sibling fields permits a [partial move](#partial-field-moves): reading `list.head` alone does not keep ownership of `list.tail`.

```fa
type List = { head: Integer, tail: List? }
let list = List { head = 1, tail = none }
let rest = list.tail -- error: MEM004: use `use rest = list.tail` or `copy list.tail`
console.log(list.tail, rest)
```


## Collections own the heap

A collection owns its elements and releases them with its storage. Construction builds fresh values directly in their final slots where possible. Passing an existing value into an insertion is a storage site and follows the category rules above.

### Heap blocks made by the compiler

The compiler also allocates recursive nodes, task frames and escaping closure environments when their lifetime requires it. Synchronization handles use reference counting. An implementation may count immutable function environments. Acquisition/subscription bookkeeping does not give their handles shared ownership; resources and Tasks are never made copyable by internal counting. Ordinary objects and strings have no reference count.

### Iterating yields references

Iteration borrows elements. It does not copy them. A loop over a mutable array can modify its elements:

```fa
mutable values = [1, 2, 3]
for item in values { item += 1 }
console.log(values) -- [2, 3, 4]
```

Storing an ordinary element copies its value. Storing a structure element requires `copy` unless it can transfer from a last-use owner; storing a unique element requires removal by an owning operation such as `take`.

### Aliases

`use` designates a place, without copying or taking ownership. It cannot outlive that place. `mutable use` can later be reseated with `reuse`; it is still a reference.

```fa
mutable values = [1, 2]
use first = values[0]
first += 1
console.log(values) -- [2, 2]
```

`use` needs a place or a call returning a reference, such as `pool.add`; a call returning an ordinary value has no place to alias. A relation field is a stored link managed by its collection, not an independently owned target. See [owned references](/advanced/owned-references) and [relations](/advanced/relations).

### Removing while iterating

An operation that invalidates an iteration's references is rejected. Use `deleteWhere` to remove matching elements, rather than deleting through a live iteration. See [iteration](/advanced/reference-checking#iteration).

## Parameters are references

Ordinary and structure parameters are borrowed, never copied at a call. A resource parameter is borrowed too. Only the explicit Task-consuming contract above transfers ownership. A method's `self` always borrows, however the method is called (`holder.show()` or `Holder.show(holder)`), even when its type holds a task: given where a function type owns its parameter, the method is `E-TYPE-1`. `mutates` permits mutation of a borrowed place and requires a mutable argument.

```fa
function append = (values: Array<Integer>) mutates values => values.push(3)
mutable values = [1, 2]
append(values)
console.log(values) -- [1, 2, 3]
```

Storing a borrowed structure is different from passing it: write `copy`. Destructuring a parameter also borrows its fields. Returning a reference is allowed only when the caller already owns its target; returning owned data follows the storage rules.

## Lifetimes and destruction

Owned values are destroyed in reverse order of declaration at scope exit, including error and cancellation paths. A moved source is no longer an owner and is not destroyed a second time. Replacing a mutable place destroys its previous value. A resource's exact written `destroy`, bound with its owner and generic capabilities at construction, runs once before its fields are destroyed. It is never selected by searching for an equal structural type.

A temporary (what a call returns, a literal, an array a `map` makes) is destroyed at the end of its statement, after a `for` loop over it. A value an iterator's `map` makes is destroyed at the end of its round: after the body of a `for` loop, or once a later `filter`, `map`, `some`, `every` or `reduce` has read it, also when a callback fails; `toArray` takes the values that reach it, and destroys them if a callback fails before it ends.

```fa
do {
	let first = [1]
	let second = [2]
	console.log(first, second)
} -- second, then first
```

## Closures

A nonescaping closure borrows its captures. An escaping closure owns immutable captures, using the same storage rules: ordinary values copy, a structure can move at its last use, and otherwise needs an explicit independent value before capture. An escaping closure cannot own any unique value, even at its last use; there is no one-shot closure exception (`MEM003`). A `mutable use` cannot be captured. Module-level values and requirements retain their separate rules in [closures](/functions/defining-functions#closures).

```fa
type Reader = () => Integer
function reader = (input: Array<Integer>): Reader => {
	let snapshot = copy input
	() => snapshot.length -- last use moves snapshot into the environment
}
console.log(reader([1, 2])())
```

Across workers, use an independent copy, a common `Mutex`, or a proven exclusive transfer invalidating the source and all its aliases. An unprotected alias or a value borrowed from `Guard.value` cannot escape its protection. A Task never crosses a worker boundary, including inside another value. See [thread safety](/advanced/concurrency#thread-safety-and-synchronization).

## Diagnostics and fixes

| Code | Message and rule | Fix |
| --- | --- | --- |
| `MEM002` | Value was moved or invalidated; it cannot be used here. A partial move names the exact path and move line; the whole owner is invalid until the field is assigned again. Also: a borrowed resource or a field needed by its destructor cannot transfer ownership; a unique value can't move while code that runs later (a `watch` block, a `derived` value, a function reading a module-level value) still reads it. | Use the new owner, copy copyable data before moving, acquire a new resource, or transfer the complete resource. |
| `MEM003` | `T` is unique or owns a unique value and can't be copied; move it instead. An escaping capture cannot own it either. | Move the owner, create a new resource, or keep the closure nonescaping. `copy` cannot fix this. |
| `MEM004` | Copying `T` duplicates a structure; write `copy value` explicitly or stop using the source so it can move. | Write `copy` at the storage site; for a capture, first create a local snapshot and capture its last use. |
| `MEM005` | The payload of an error member owns a unique value: an error is copied as it travels, and a unique value has one owner. Reported once per member, on its payload, naming the member and the unique field or payload. | Carry data that describes the resource (an identifier, a path, a message) and keep the resource with its owner. |

The following deliberately invalid example documents `MEM004`. Enforcement is a later implementation slice:

```fa
let source = [1, 2]
let duplicate = source -- error: MEM004: write `copy source`
console.log(source, duplicate)
```

A move invalidates the references into the moved value (`REF001`):

```fa
let tasks = [start do { 1 }]
use borrowed = tasks
let owner = tasks
console.log(borrowed.length) -- error: REF001: use `borrowed` before the move
```

An explicit copy cannot consume a unique value (`MEM003`):

```fa
function invalid = (task: Task<Integer>): Task<Integer> => copy task -- error: MEM003
```

## Complete owners of links

A [link](/advanced/relations#links-without-a-reverse-side) borrows its target; it never owns, recursively copies or destroys that target. The **complete declared owner** contains every target collection and holder below one ordinary record. Its ordinary category still governs moves/copies: unique payloads make it unique (`MEM003`), a borrowed parameter cannot give it away, and keeping two structure owners requires explicit `copy`.

Moving/returning that complete owner transfers its storage and invalidates old aliases. `copy owner` copies each owned payload once and makes every internal link designate the copied target, preserving cycles and shared children. A record containing just one pool and its internal links can also be copied as a whole. Relation fields inside the owner retain their existing remapping rules.

A link-bearing element or Array of holders cannot move/copy out independently, be returned as ordinary data, thrown or captured in an escaping closure. Borrow with `use`, return `T in parameter.path`, or explicitly construct a projection of ordinary data. `copy model.nodes` is refused when its element template needs the enclosing binding or another pool; copy model instead. You can move or copy holders between places within the same owner, including when an Array shifts its elements. The same restrictions apply through a generic function or a structural view: neither can turn a borrowed node into an independent owner. Replacing a linked node writes its outgoing links from the replacement and keeps its element place for incoming links, unlike relation-side preservation.

Target-only reset is permitted only when all its incoming holders die with it. Otherwise replace the complete owner; clearing a visible optional field is not a proof about all possible holders. The [containment rules and diagnostics](/advanced/reference-checking#link-containment) also constrain broad mutation helpers and destructors. A destructor cannot access a pool dying in its same boundary. Error/cancellation cleanup destroys only initialized owned payloads, never follows edges, and performs unique cleanup once.

## References

Local references name their owner and are checked statically. Stored references are [relations](/advanced/relations), with maintained reverse sides, or explicit links contained by a complete growing-collection owner. Moving an owner invalidates its local references, even when the physical address stays the same. No raw pointer or lifetime annotation is needed outside foreign code. See [reference checking](/advanced/reference-checking).

## Summary

`let b = a` preserves ordinary value semantics, moves a structure at its proven last use, transfers a unique owner, or shares a synchronization handle. `copy a` visibly duplicates copyable owned data. `use b = a`, borrowed calls and iteration create no copy.

:::implementation
## Implementation details

### Native and WebAssembly

A move transfers headers/pointers or inline fields and clears the source's ownership/drop state; it never walks or duplicates a collection's payload. Returned fresh aggregates build into their final destination under the existing return ABI. A mutable or escaping collection starts in suitable storage: never construct in a frame and add a hidden deep copy to rescue its escape. Scope, replacement, error and cancellation cleanup agree on which path owns each value.

`copy` invokes the existing type-specialized copy operation: flat data copies inline; collection headers receive independent storage and every owned item is copied recursively. Shared handles retain their state; unique values have no copy operation. Copies preserve contents rather than spare capacity. Recursive copy and destruction must handle arbitrary finite depth without growing the native call stack; this is a backend obligation of the recursive ownership slices. Linked collections copied as one owner remap links to their copied targets; detached element copies lose links under the relation rules. An explicit copy of an arena-backed view must materialize independent storage before the ancestor arena dies.

### Strings

Strings have no reference count. At most 23 bytes are inline and copy like a scalar. Literals use static storage and are never copied merely to store their value. For a longer string, an assignment or store is a move at last use; otherwise it is a view if the destination is immutable, does not outlive the source, and no mutation of the source occurs while the view lives. Escape and lifetime facts must prove those conditions. Otherwise it makes one allocation and one block copy of the bytes. `use` rules that copy out. A mutable string first obtains writable storage before changing static or borrowed bytes. See [strings](/values/strings#implementation-details).

### Root regions of recursive values

The nodes of a recursive object or union can be allocated in a region that belongs to the root: a bump allocator over a linked list of 1 KiB chunks (`ARENA_CHUNK_SIZE` in the runtime), whose first chunk holds the `FaArena` record (owner, next chunk, bump, end, cleanup records). A node finds its region by masking its address to the chunk size; nodes carry no header of their own. A builder, a named synchronous function that constructs the root, runs between `fa_arena_enter` and `fa_arena_leave` (`wrap_tree_builder` in `src/lower/trees.rs`); a nested builder joins the current region. Dropping the root releases the whole region at once (`fa_arena_drop`): its cleanup records run, then its chunks are returned.

**The proof.** A type is built in a region only when the analyzer proves it for the whole program (`packages/analyzer/src/regions.rs`). Each unit publishes claims with stable identities of types and builders (`unit_claims`): its constructors, its forbidden uses and the roles of its arrays. The first module also publishes the sorted manifest of the scanned modules (`packages/analyzer/src/closed_world.rs`). `resolve_claims` gives positive facts only when every module of the manifest contributed: a missing contribution, or one marked opaque, gives no fact at all. A file is opaque when it has an analysis error or a deferred body, calls or declares foreign functions, has a generic or `async` function, a key loop, or a `Task` type. Whole-module and per-unit compilation read the same resolved facts (`regions.roots` in `src/facts.rs`, read by `Lowering::region_fact`), and a unit records every answer it consults, so a cached object is reused only when those answers are unchanged.

**What the proof admits.** A type is refused when a payload is generic or unknown, a resource, a task, a function, a unique value, a relation or a reactive field. A root is refused when it is captured, referenced (`use`, `reuse`, `provide`), held in another container, returned in an array of roots or constructed outside an admitted builder, and when a field of a node is assigned or updated. Nodes are immutable once built: inside a builder, a `mutable` local of the builder may be assigned another root, or a child array of fresh origin, and `push` and `reserve` are the only admitted mutating methods, on a child array local to the builder. In a union, a fresh array literal of roots built inside a builder is a child array: it belongs to the region (`child_array_key`, `fa_array_new_region` and `fa_array_into_region` in the runtime), and its destruction frees only a buffer that did not fit in a chunk, never the nodes. An array of roots outside a builder owns an independent region per element. Recursive objects keep their child arrays on the heap.

**The backend's own guards.** A positive fact alone selects no representation. The backend also needs a type without `destroy`, a node that fits in a chunk with the arena record, and a supported payload (`tree_shapes` in `src/lower/trees.rs`). It allocates no region in a program with tasks or in a C library (`prepare_tree_arenas`).

**Copies.** Copying a root, or a subtree out of a region, builds the copy in the current region, or in a new one, with its own owner (`box_rec` and the copy helpers of `src/lower/ownership.rs`): a copy never shares the lifetime of its source's region. An owned temporary root extends its own region instead (`fa_arena_enter_owned`): that is a move.

**Compressed links.** On 64-bit Linux and the freestanding target (`Runtime::reserves_arena_space`), a whole-module build reserves one address range for the chunks of every region of the process: from 2 GiB, up to 32 GiB, halved until the system grants it, at least 64 MiB, and committed 1 MiB at a time (`ARENA_SPACE_START`, `ARENA_SPACE_END`, `take_arena_page_locked`), so that a link between nodes fits in 32 bits: the address divided by 8, 0 for absent (`compress_tree_links`, `edge_address`). Chunks from that range are reused, never returned to the system. Per-unit builds, wasm and `FA_COMPRESSED_LINKS=0` keep pointer links. The compact payloads of unions in those regions are described in [unions](/types/unions#compact-payloads-of-recursive-unions).

### JavaScript

A move is a JavaScript assignment; source invalidation is checked at compile time. Explicit `copy` uses the existing generated typed copier (or the runtime structural copy helper where required): primitive arrays use `slice`, nested owners copy recursively, synchronization handles retain identity. An ordinary object copy preserves value semantics; a Fa string is a JavaScript string. The engine manages ordinary object storage; generated cleanup still handles resources, tasks and counted handles deterministically.

Copy/read/write/drop operations and binary worker codecs are generated at build time from analyzed types; generic consumers receive the required concrete operations. Execution does not compile functions, interpret Fa schemas, or serialize protected data as JSON. Recursive copies use a worklist rather than the JavaScript call stack.

The values an iterator's `map` makes are owned by the chain (`made_items_drop`, `generate/resources.rs`, read back from the syntax through `filter`, `firstValues` and the locals naming a chain, as the native `iterator_plan`): a `for` loop, a later `map`, `some`, `every` or `reduce` reads them through `faHeld`, which destroys each one when the next is read or the consumer stops; a later `filter` is `faFilterMade`, which destroys those it refuses; `toArray`, and an array's `map` of values holding a resource, are `faToArray`, which destroys what it collected when a callback fails. A `for` loop over a temporary array destroys it in a `finally` after the loop (`temporary_resource_drop`).

### Integration status

The category of a type is one query of the type store, `TypeStore::ownership` (`packages/analyzer/src/types/ownership.rs`): an iterative walk of the owned data (fields other than relations and methods, collection items and keys, tuple items, union alternatives, the payloads a named union's mask selects, recursive targets) that stops at every boundary of the table (a Task, a resource, a built-in lifetime owner, a synchronization handle, a type parameter); a cycle of owned data is a structure. A walk that reads an unfinished declaration answers `Unresolved`, unless it finds a unique value. The answer is not cached.

`MEM005` reads this query once the file's declarations are complete (`finish_error_payloads` in `check/errors.rs`): a payload whose category is `Unique` is refused. A `Dependent` payload (`Bad = { item: Item }`) is not checked at its instantiations yet (`Failure<Task<Integer>>` is accepted), and an `Unresolved` one is not refused: a payload owning an instance of a generic union (`{ held: Maybe<Task<Integer>> }`) is accepted (`design/todo.md`).

The copy conditions of generic bodies on a unique type are checked (`packages/analyzer/src/check/copied_params.rs`, E3g): a type parameter is copied when one of the copies the compiler decides in the body is of a value owning one of its values (`TypeStore::owned_params`, the parameters that make the category `Dependent`; a callback's signature or a `Mutex<Item>` owns none): a stored value that is not fresh nor moved (`lower::copies::transfer` answers a copy or a share), an explicit `copy`, a capture of an escaping closure. The last use of a local owning such a value moves. The fact passes through the interface (`Interface::copied_params`) and to the generic code that binds the parameter to its own; the parameters of a generic function type are copied, since the function given is unknown where its value is called. A binding of a copied parameter to a unique type is `MEM003`, naming the copy. The structure condition (`MEM004`) is not checked yet.

The `copy` syntax and existing copy operations are available in this slice. The category query exists; its use by the checks, `MEM004`, complete `MEM003`, alias/branch/loop moves, unique-resource borrows, portable generic/capture conditions, recursive moves and binary transport are the subsequent ownership slices. The rules above are the specification those slices must satisfy; current acceptance of a prohibited copy is not permission to rely on it.

The analyzer separates readers that borrow an enclosing frame (`borrowing_read_later`: a started block, a started call and its arguments, a `watch` body, a `derived` value, a local function used as a value, or a module-level binding read by a function) from escaping `View::Lambda` closures (`read_later`), resolving captures through `use`/`reuse`/`for`/`when ... as` owner roots (`check/moves.rs`). A callback that does not escape and a direct call of a local function track their captures at the call site in the body's CFG instead. An O(V + E) worklist pass (`compute_shared_bindings`) publishes `Analysis::shared_bindings` (`copies::is_shared`) for every local whose JavaScript runtime object may be shared with another immutable binding, pattern binding, thrown error payload, or escaping closure.

The last use itself is decided once, in the analyzer, from the control flow of each body (`check/moves/graph.rs`): one event per node that reads a local (a name, a name through a `use` or `when ... as` alias, the captures of a lambda where it is created, the captures of a local function where it is called), defines one (a declaration, a `let`/`mutable` destructuring pattern binding in evaluation order with conditional defaults and failure edges, or an assignment of the whole name: the value it replaces is no longer read, so its last read before the assignment moves; except `x = []` on a growing collection, which keeps the collection's memory and so reads the old value), stores a value or can fail; edges for the sequence, the branches of `if`, `when`, `and`, `or` and `??`, the back edge of a loop, `break`, `continue`, `return`, and the failure edge to the lexical `catch`. A call keeps earlier non-scalar arguments, boxed unions, spreads, `PLACE` reads, `element_view` calls, and lambda captures borrowed across later arguments while allowing unboxed non-owning scalar reads (such as `bytes.length`) to finish without pinning a later move or conversion. A store of a conditional, a block or a loop is a store of each of its reachable results (`for_each_stored_result` over `result_inputs`: the branches of `if`, `when`, `catch` and `??`, the final expression of a block, the `break` values of a loop, at any depth; a result the checker found unreachable, `UNREACHABLE`, stores nothing), for the move flags and for the consumption of a value that can't be copied alike (`consume_local`): a value leaves through a result position as it would written directly, so `let other = if flag { tasks } else { [] }` takes `tasks`. What a result may take is decided by `taken_root` (`check/foreign.rs`): a name or a chain of fields of a name (parentheses included) is taken from its root, the only places the engines give up (`moved_reads`: JavaScript's `moving_read` and `field_moved_out`, the native `Name` lowering and `is_place`); any other result is fresh when `places_of` gives it no place and its origins no bound, and `MEM002` otherwise, with a message chosen from its places (an item step names the collection's owning removal). The fields and items of a literal, the key and value of each entry of a map literal, the left operand of a `String` `+`, and the source of a conversion between text and bytes (`String#toUtf8`, `Bytes#toArray`, `Bytes.from`, `String.fromUtf8`: `builtins::effects::takes_source`) and the argument a built-in keeps (`builtins::effects::stores_arguments`: `push`, `add`, `Channel#send`…) are all copy sites (`note_copy_site`); a spread (`copy_spread`), a built-in that copies the items of its source (`copy_built_items`, `builtins::effects::copies_items`) and the bindings of a `let`/`mutable` pattern (`copy_pattern_bindings`) are checked as an explicit `copy` (`copies_unique`: the generic fact, and `MEM003` for a unique value), since no engine gives up the source's items or a part of a destructured value; and `owns_memory` includes `Bytes` and recursive types (`Rec`); unstored `??` operands of concrete copyable owning types are recorded as storage-only move sites (`note_storage_move_site`). Once a call is checked (`after_call`), what the flow took inside its span (the arguments it consumes, `move_arguments`; `reduce`'s initial value, `apply_call_effects`; what an argument's evaluation took) is checked against the functions the call runs (`refuse_reads_after_taking`, `check/moves.rs`: its callee and the local functions given to it, `called_closures`, and the lambdas written as arguments): their reads by place in what a run executes (`read_when_run`: the body, the defaults not given, a nested local function once named), and conservatively the locals the local functions they call capture (`called_captures` keeps one function per capture, so a sibling field read through a call is refused too). A task combinator (`Task.all`, `any`, `settled`) takes its argument like an argument a function consumes (`move_handles`); and a value declared outside the function being walked (`is_outer_value`: a module-level value, or a local captured by a local function, a lambda, a started block or a reactive body, each walked with its own flow) can't be taken from. One backward pass over bit sets publishes two flags: `NodeFlags::MOVE` (`copies::is_move`, exclusive logical move valid on JavaScript and native: not in `read_later`, `shared_bindings`, or `storage_only_sites`) and `NodeFlags::STORAGE_MOVE` (`copies::is_storage_move`, independent-storage move valid on native: not in `borrowing_read_later` and not unique). A parameter that borrows (a resource, a value holding no task), a loop variable, a `use` alias and a field are not sources of a move yet. The engines move a local only where the analyzer decided it: JavaScript reads `copies::is_move` and `copies::is_shared` (and `is_owned_local` refuses to move shared locals on `return`); native lowering reads `copies::is_storage_move` and `moved_reads`, adding only vetoes of representation and storage (a frame-local collection, a shared or split-view-holding local, a part of a value), unwrapping grouped map literal entries directly, and borrowing printed `Bytes` without an owning snapshot copy. A default value may read the parameters before it but never take one (`MEM002`, `refuse_taken_parameters`): the body owns them; its parameter receives each result of the default, and whatever the default consumed while it was checked counts too.

### Complete-owner link operations

Native copies of flat linked payloads copy runs once per page/segment, rebuild headers/directories and preserve ordinal bytes without edge fixups; owning payloads and ordinary relations still use specialized operations. Moves transfer headers. Stable fixed-stride union slots copy/drop only their active payload. Never use recursive owning-child copy/drop for links or assume TLS root builders/near-far addressing.

JavaScript complete-owner copies allocate all destination nodes first, then fill owned data and edges through one temporary old-to-new map; reads and stores need no map. Whole-element replacement mutates the target object rather than swapping its collection entry. Erased generic operations receive the analyzed storage/copy contract. Interpreter owner IDs/ordinals become symbolic graph constants, not host pointers. These link operations land after the shared ownership enforcement; unsupported detached copies remain rejected throughout.

:::
