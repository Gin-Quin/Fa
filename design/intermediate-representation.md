# Intermediate representation

The intermediate representation (IR) is the only thing an engine reads. The [lowering](compiler-architecture.md#pipeline) writes into it every answer about the meaning of a program, so that the interpreter, the JavaScript generator and the native engine cannot answer differently.

This page specifies the IR through [level 3](compiler-architecture.md#language-levels). Section 6 lists the work still to come. The [crate](../packages/ir/) is `fa-ir`.

## 1. Principles

1. **A program is a list of functions, a function is a list of statements.** A statement does one operation. Its operands are constants and places, never other operations. The order of the statements is the order of evaluation.
2. **Every intermediate value has a name and a type.** The result of an operation goes to a local or a place below it. No value is hidden inside an expression.
3. **Control flow is structured.** A function body is a tree of blocks: `if`, `loop`, `break`, `continue`, `return`. The generated JavaScript keeps this shape.
4. **A block is a scope.** A local is declared in a block and lives until that block ends. The [cleanup](#cleanup) registered in a block runs at each of its exits.
5. **Nothing is implied.** A runtime check, a conversion, the target of a `break` are written. An engine never infers one from the types or from the position of a statement.
6. **The IR depends on the target.** The lowering knows the target. The bounds of an `Integer` are those of the target, written in the types.

A program in its text form:

```
file "main.fa"
entry %entry

function fib(n: Int53): Int53 {
	local %0: Boolean = less(n, 2)
	if %0 {
		return n
	}
	local %1: Int53 = subtract(n, 1) or stop "Integer" at 5:6
	local %2: Int53 = call fib(%1)
	local %3: Int53 = subtract(n, 2) or stop "Integer" at 5:19
	local %4: Int53 = call fib(%3)
	local %5: Int53 = add(%2, %4) or stop "Integer" at 5:2
	return %5
}

function %entry(): Void {
	local i: Int53 = 0
	loop @0 {
		local %0: Boolean = less(i, 10)
		local %1: Boolean = not(%0)
		if %1 {
			break @0
		}
		local %2: String = to_text(i)
		local %3: String = concatenate("fib(", %2)
		local %4: String = concatenate(%3, ") = ")
		local %5: Int53 = call fib(i)
		local %6: String = to_text(%5)
		local %7: String = concatenate(%4, %6)
		call console.log(%7)
		i = add(i, 1) or stop "Integer" at 11:6
	}
}
```

## 2. Structure

### 2.1 Program

A program names one function as its **entry**. Running the program calls this function without parameters. The entry runs the initializers and top-level statements and can call a source entry function. It returns `Void` for status zero or [an integer](../conformance/ir/level-2/arguments.ir) whose low eight bits give the status. An entry of either result type [may fail](#34-failures).

A [test file](../packages/ir/tests/programs/test-entries.ir) also lists independent test entries in source order. Each records a name, a mode, a function identifier and the declaration location. A test function takes no arguments and returns `Void`, and may fail. Its body includes its own initializers. The ordinary entry of a test file is empty.

Function names are unique in a program. A source identifier starts with an ASCII letter or `_` and continues with ASCII letters, digits and `_`. Generated names begin with `%` followed by an identifier or a number. The next functions of the same name are `name.1`, `name.2` and so on, which lets two files use the same name.

A name is never one of the words the text form reserves: `if`, `else`, `loop`, `break`, `continue`, `return`, `function`, `or`, `true`, `false`, `none`, `throw`, `throws`, `do`, `catch`. Fa reserves them too, so no name of the source is lost.

Each function records one source **file**. Runtime checks, assertions and test declarations carry a line and character column counted from one. A location normally uses the function's file, as in `at 4:19`. A location in a different file names it explicitly, as in [`at "data/Row.fa" 8:12`](../conformance/ir/level-2/location.ir). The override applies only to this operation.

### 2.2 Function

A function has a name, a file, parameters, a result type, locals and a body. The parameters are its first locals, in order.

A function that may fail also has an **error type**, written `throws` and a type with values after its result type: `function load(path: String): Int53 throws { path: String, code: Int8 } {`. It is the type of the errors that [leave the function](#34-failures). A function that cannot fail writes nothing. The IR asks nothing of this type but to have values: that an error is a member of an `Errors` type is the business of the checker.

An **async** function can wait, and let other [tasks](#35-tasks) run meanwhile: `async function load(id: Int53): String {`. Only an async function makes a call that waits.

A **foreign** function has [a call of C](foreign-code.md) in place of its body, as in `function length(text: String): UInt64 foreign symbol strlen(text)`. It says how C receives each argument. A call of it is like any other: C can change what a `mut` parameter designates, and keeps nothing.

A **platform** function has [a function of the runtime or of a JavaScript file](platform.md) in place of its body. It can be async.

A **local** has a name, a type and an [ownership mode](#ownership-modes). Ordinary declarations and handler bindings own their values. Source names gain `.1`, `.2` and so on when repeated in one function. Temporaries use `%0`, `%1` and so on. Each name is unique in its function.

Parameters borrow by default. Write `mut values: Array<Int53>` for a parameter whose storage the call can change, and `own values: Array<Int53>` for one that takes ownership. An [indirect call](../conformance/ir/level-3/owned-argument.ir) carries the same mode in its signature, as in `Function<(own Array<Int53>): Void>`. The modes of the remaining parameters survive partial application. The [module interface](incremental-compilation.md#what-crosses-a-module-boundary) exposes these modes to callers. The choice of transfer at a particular call and the cleanup needed on each path belong to the calling body.

The word `followed` before a parameter, as in `followed items: Array<Int53>` or `Function<(mut followed Array<Int53>): Observer>`, says that an [observer](#36-reactivity) can look at the place of the argument [after the call](../conformance/ir/level-6/followed-parameters.ir). The caller then lends the place itself, with the indices that it has at the call, whatever the engine does for the other parameters. Before a number, the function receives [the place and not its value](../conformance/ir/level-6/followed-numbers.ir), and changes it only if the parameter is also `mut`. The [builder](lowering.md#observers) writes this word before the numbers that a local function captures, and the [reactivity pass](lowering.md#reactivity-pass) before the other parameters.

The word `shared` after `mut`, as in `mut shared one: Array<String>`, says that a local function can also change the place [by the name of its owner](../packages/lowering/tests/programs/nested_functions.ir): another parameter, such as `mut box: { rows: Array<String> }`, or a module value. The engines need nothing more. The [loans](lowering.md#loans-of-tasks-and-observers) then count both names as one place.

The word `live`, as in `live items: Array<Int53>`, is `followed` for a place that [tasks take turns to change](../packages/ir/tests/programs/reactivity.ir): what a component declares. The engines read both words as one. The loans then let other code change the place while a task uses it.

### 2.3 Types

| Type | Text form | Values |
| --- | --- | --- |
| Integer | `Integer<minimum, maximum>` | The integers of the range, bounds included |
| Fields | `Fields { read, nested.write, nested.execute }` | One unsigned bit per leaf in the given order |
| Big integer | `BigInt` | All integers, with arbitrary precision |
| Enumeration | `Enum { red, green, blue }`, `Enum { pending = 0, active = 1, archived = 9 }` | The integers named by its members |
| Percentage | `Percentage` | A fraction held in binary64 |
| Float | `Float64`, `Float32` | IEEE 754 binary64, binary32, on every target |
| Boolean | `Boolean` | `true`, `false` |
| String | `String` | A sequence of UTF-16 code units, which may hold a lone surrogate, compared by code unit: see [strings](#strings) |
| Bytes | `Bytes` | A fixed number of writable `UInt8` items, in order |
| None | `None` | `none` only |
| Record | `{ x: Int53, y: Int53 }` | One value per field, in order |
| Tuple | `(Int53, String)` | A record whose fields are named by their positions `0`, `1`, … |
| Array | `Array<Int53>`, `Array<{ x: Int53 }?>`, `Array<Array<String>>` | Any number of values of one item type, in order |
| Growing array | `GrowingArray<Int53>` | An array that only gains items, at its end. No item ever moves |
| Inline array | `InlineArray<Int53, 4>` | An array of at most this many items. A new last item moves no other one |
| Pool | `Pool<Int53>` | An array that frees the slot of an item it loses. No other item moves |
| Columnar | `Columnar<{ x: Int53 }>` | A pool of records, whose fields native code [stores apart](native-code.md#columnars) |
| Set | `Set<String>` | Unique items in insertion order |
| Map | `Map<String, Int53>` | Key and value pairs in insertion order, one pair per key |
| Function | `Function<(Int53, String): Boolean throws Check.Failed>` | A callable with these remaining parameters, result and optional error type |
| Async function | `Function<async (Int53): String>` | The same, for a callee that can wait |
| Task | `Task<String>`, `Task<Void throws Check.Failed>` | The only handle of a [started call](#35-tasks), with the result and the error type of its function |
| Observer | `Observer` | The only handle of a [derived value or a `watch` block](#36-reactivity) |
| Source | `Source` | A handle on [who depends on a place](#36-reactivity) |
| Cell | `Cell<Int53>`, `Cell<{ count: Int53 }>` | A counted handle on contents that all its copies share |
| Worker | `Worker<"Stock@1f", { state available: Int53 }>` | A cell whose contents only its [actions](#actions-of-a-worker) open. The text names its declaration. |
| Tagged | `Shape.Point`, `Shape.Labelled(String)`, `Shape.Circle({ radius: Float64 })` | One named union member, with its data if any |
| Transparent tag | `Greeting.Hello(= String)` | A distinct alternative whose printed form is its data |
| Union | `Int53 \| String`, `Float64 \| { x: Int53 } \| None`, `Int53?` | The values of any one alternative |
| Recursive | `Rec<0>` | The values of an entry of the [layout table](#recursive-types) |
| Selection | `Selection<Array<Int53>, Int53>`, `OptionalSelection<Array<Int53>, Int53>` | A [path below an owner](#references-returned-by-a-function), or its absence for the optional form |
| Void | `Void` | None: only the result type of a function that returns nothing |
| Never | `Never` | None: only the result type of a function that never returns. A call of it ends its path, as `return` and `stop` do. |

An integer type carries an inclusive interval and whether it uses a wide representation. The text form names the signed and unsigned 8-, 16-, 32-, 64- and 128-bit types, `Int53` for −(2^53 − 1) to 2^53 − 1, and `NativeInteger` for the native signed 64-bit `Integer`. Other ranges print as `Integer<lo, hi>` or `WideInteger<lo, hi>`. Explicit 64- and 128-bit types and their refinements keep their wide representation even if their current value fits in a byte.

Bounds and constants are exact from −2^127 through 2^128 − 1. The hull of disjoint signed and unsigned alternatives can span both ranges. Each endpoint still fits one of the two integer types. The interpreter uses `ethnum::I256` for integer values and `U256` for a product of two unsigned 128-bit integers. Exponentiation bounds the computation before allocating any large result.

A value of an integer type can go where any integer type is expected: a declaration, an assignment, an argument, a `return`, the result of a call. When the range expected is not wider, the checker proved that the value is inside it, as it does for arithmetic without an overflow suffix. The validator cannot verify this proof and trusts it; the other engines trust it too. The interpreter verifies it each time an integer enters a local, a parameter or a result: when the value is outside the range, it writes `internal error: 11 is outside Integer<0, 10> (function main of main.fa)` to the standard error and exits with the status 70. No statement runs after it. A constant is exact, so it must be inside the range it goes to.

A value of `Float32` goes where a `Float64` is expected, as an integer goes into a wider range: every binary32 value is a binary64 value, and no engine does anything for it. A `Float64` never goes where a `Float32` is expected: `to_float` converts it. A float constant goes into a `Float32` only when it is a binary32 value exactly, as an integer constant goes only inside its range. Into a `Percentage`, it is the fraction: `0.5` is 50%. The interpreter verifies that a value entering a `Float32` place is a binary32 value, as it verifies a range: `internal error: 0.1 is outside Float32 (function main of main.fa)`, which no valid program can reach.

An **enumeration** lists its members in declaration order. Each member names a distinct nonnegative integer. The names, values and order determine the type. Distinguishing source declarations that give the same IR type is the checker’s responsibility.

The integer rule above also applies between an integer type and an enumeration in either direction. A constant entering an enumeration must be the value of a member. For a place or call result the validator trusts the proof and the interpreter verifies membership at each store, argument and result. For example, storing `5` from an integer local in `Enum { red, green, blue }` gives `internal error: 5 is outside Enum { red, green, blue } (function main of main.fa)` and status 70. One enumeration accepts another only when they are the same type.

A record holds its fields in order. Each field has a unique name and a type with values. A [private field](../conformance/ir/level-2/private-field.ir) has a leading `#`, and [the one that holds the links of a relation](relations.md) has a second name after another `#`, as in `#people#bestFriend`. Stores retain it like any other field. Equality and printing skip it. A record can contain other records, as in `{ name: String, position: { x: Int53, y: Int53 } }`. It can have optional fields and can itself be optional, as in `{ name: String? }?`.

A **tuple** is a record whose fields are named by their positions, `0`, `1`, … in order, with at least two items, as in `(Int53, { x: Int53 }?)`. A field of an object is named by an identifier, which never starts with a digit, so the names of a record say which of the two it is (`fa_ir::is_tuple`).

An object accepts another when each expected field finds a field of the same name whose type it accepts. This holds at every depth. The given object can have more fields and its fields can be in another order. Even an optional field must be present, though its value can be `none`. A tuple accepts only a tuple of the same length, item by item. An object never accepts a tuple, even when the object has no fields.

An **array** accepts another array when its item type accepts the source item type by the field rule. The item type can be any type with values, including a union. A tuple and an array share a kind but neither accepts the other.

The **storage** of an array (`Array`, `GrowingArray`, `InlineArray`, `Pool` or `Columnar`) decides which changes leave its items in their places, and so which references survive them. It gives no kind of its own. A [store](../packages/ir/tests/programs/array-storages.ir) copies or moves the items into the storage of its destination. A borrowed argument stays where it stands, so it keeps its storage at every depth.

A [pool](pools.md) has **slots**: its indices are those of its slots, and a slot can be free. A place never designates a free slot. Its items have no order, so an array goes into a pool and never the reverse, a pool never equals an array, and no key of a table contains one. An array goes in with its first item in the first slot. A copy of a pool keeps the free slots. Every rule of a pool holds for a columnar. The two storages never match, so a conversion adds the items one by one.

A **table** is a set or a map. Its item type is the element type for a set and the tuple `(K, V)` for a map. Its key is the whole element or the first tuple item, respectively. Table stores require identical table types. Every key must support equality.

A **function type** describes a call after capture. Its parameters with their types, ownership modes and `followed` words, its result and its optional error type must match exactly on a store. Parameter names, defaults, source contracts and generic parameters have no IR representation. The checker specializes generic calls and supplies adapter functions when a conversion is needed.

A **task type** must match exactly on a store too. A handle moves and is never copied. A task has no equality. It prints as `<Task>`, in another value only. An **observer** follows the same rules and prints as `<Subscription>`.

A **cell** holds what several names [share](threads.md). `record(x)` into a cell creates the contents and their first handle, and a copy of a cell is one more handle. The path `cell[contents]` goes [through the handle](../conformance/ir/level-7/cells.ir), so a store or a loan below it changes what every handle reads. The contents end with the last handle. Cells match exactly on a store, have no equality, and print as `<shared>`, in another value only. A move can't take a part of the contents, and a union that holds a cell has `None` as its only other alternative. A **worker** is a cell that also names the type of the source, so two workers with the same contents are two types.

A **pointer** is an [address in the memory of C](foreign-code.md), written `Pointer`. It is a scalar: a store copies it, and nothing destroys what it designates. It has an equality but no order, and prints as `<pointer>`, in another value only. A union that holds one has `None` as its only other alternative.

A **source** can have several handles, which `source(path)` and `copy` make. It stands in a local, a parameter, a module value or a closure, beside the place that it follows, and is never a part of a record, a collection or a member. So a copy, a move or a comparison of a value never meets one. A source has no equality and is never printed.

A field or a local marked `state`, as in `{ state name: String }`, is a note of the lowering for the [reactivity pass](lowering.md#reactivity-pass). It means nothing to an engine. The records with and without this mark are the same type, so a place of one is lent [as the other](../conformance/level-6/fields/views.fa) without a copy.

A [byte sequence](../conformance/ir/level-1/bytes.ir) keeps its own kind. It can coexist with an array or tuple in a union. `to_bytes` and `bytes_to_array` explicitly copy between `Array<UInt8>` and `Bytes`. A path to an item can change a byte, and a slice can take any contiguous subsequence. Neither changes the length of the source.

The rule applies to declarations, assignments of locals, fields and items, operands of `record` and `array`, arguments and results. A store keeps just the destination fields in their declared order. For example, storing `{ powers: String, name: String }` in `{ name: String }` keeps only `name`. The interpreter verifies the promises of the retained fields as it selects them. A broken promise reports the offending value and the expected field type.

A **tagged type** has a fully qualified member name and optionally one data type with values. The data can itself be a union or tagged type. The tag, its data type and the transparency of its printed form determine its identity. A store requires the same tag and the same presence of data. The destination data type must accept the source data type by the field rule. Crossing between a member and its data requires an explicit constructor or path step.

A **union** has at least two alternatives, one per kind in the following order. Each distinct tag counts separately.

1. A number (an ordinary integer range, an enumeration, a Fields type of up to 32 flags, `Float32`, `Float64` or `Percentage`)
2. A wide number (a wide integer range, a Fields type with more than 32 flags or `BigInt`)
3. `Boolean`
4. `String`
5. `Bytes`
6. An array or a tuple
7. A set
8. A map
9. A function
10. A task
11. An observer
12. A source
13. A cell
14. An object
15. Tagged alternatives in lexicographic order of their full tags
16. `None`

Both numeric kinds can coexist, as in [`Int53 | BigInt` and `Float64 | UInt64`](../conformance/ir/level-1/numeric-kinds.ir). The runtime representation selects the alternative. With [two fixed integer ranges](../packages/ir/tests/programs/integer-representations.ir), a store of a typed integer preserves its kind. A bare integer constant takes the ordinary kind within `Int53` and the wide kind beyond, unless only the other kind holds it. A constant ending in `n` is a `BigInt`.

Each alternative has values and is itself a single type. `Type::union` flattens nested unions, orders the alternatives and returns a sole alternative directly. Repeated kinds stay visible for validation. The printer writes a pair ending in `None` as `T?` and every other union with ` | ` between alternatives. For example, `String | Int53?` prints as `Int53 | String | None`.

#### Recursive types

A type is a finite tree. A type that contains itself names an entry of the [layout table](../packages/ir/src/program/layouts.rs), written before the entry point.

```
layout 0 = { item: Int53, next: Rec<0>? }
```

`Rec<0>` stands for the record on the right wherever a type is expected. In memory, an entry has the key of its declaration in place of a position, and a tag ends with the key of its own. A function can then [join the program of a later build](incremental-compilation.md#identity-across-edits) without rewriting its types. A path step reveals one level of it, and its fields point back to the table. An entry is a record, a tagged member or an array. Every entry must have a value of finite size (`ValidLayout`): each field of a record is needed, one alternative of a union is enough and an empty collection is finite. The [recursive program](../conformance/ir/level-3/recursive.ir) builds, copies and changes a list.

#### Union values

**A union value is the value of its alternative.** No operation wraps or extracts it. A store is valid when some source alternative can go to some destination alternative, counting a plain type as its own sole alternative. This applies to every store described above, including the fields of a record. A constant must fit exactly. For example, neither `none` nor `10` can enter `Integer<0, 9> | String`.

When a destination is narrower, the checker proved which alternative the value holds. The validator and generated code trust that proof. The interpreter verifies the actual value at each store, argument, result and path step, alongside the range checks. A broken proof gives status 70 and a message such as `internal error: "text" is outside Int53 (function main of main.fa)`.

Scalar operations other than equality, `is`, `to_text` and the console calls require plain operands. The lowering first stores a narrowed value in a plain local, as in `local %0: Int53 = x`.

### 2.4 Operands and constants

An operand is a constant or a **place** with an optional [ownership operation](#ownership-and-cleanup). A place is a local followed by a path of zero or more steps, as in `line`, `line.start` or `line.start.x`. A step can select a field, member data, a collection alternative or an indexed item. A field step selects a field by position in a record. The text writes an object field by name as in `line.ends[1].x` and a tuple field by position as in `pair[0]`. A step through a union selects the object alternative for `.x` and the tuple alternative for `[0]`. The positions in memory count all tuple items before all object fields, so these steps remain distinct. The [union rule](#23-types) applies to both reads and assignments.

A data step selects the data of a tagged alternative. For example, `shape[Shape.Circle].radius` reads a float and `label[Shape.Labelled]` reads a string. Positions count tuple items first, then object fields, then one slot per tagged alternative with data in tag order. A lone member with data has position zero. As for a field, the step promises that the value holds the selected alternative. The interpreter verifies the promise on reads and writes. An assignment can pass through a data step, as in `shape[Shape.Circle].radius = 2.0`. To replace the entire data, assign a new tagged value to the containing place.

A [shared field step](../conformance/ir/level-1/shared-fields.ir) such as `a[A.Left|B.Right].count` lists at least two distinct tags. Each must carry a record with the named field of exactly the same type. The records may list their fields in different orders. The interpreter verifies the active tag and resolves the position on its layout. The same step serves reads and writes.

An **index step** takes a local or constant of integer type, as in `items[index]`, `grid[row][column]`, `users[index].name` or `line.points[0].x`. Brackets select a position on a tuple and an index on an array, set or map. Every index promises `0 <= index < length`. The interpreter verifies both promises on reads and writes. A broken bound gives `internal error: index 3 is outside an array of 3 items (function main of main.fa)` and status 70. There is no indexing from the end in the IR.

When a union contains several indexed collections, [`[as:array]`, `[as:set]` and `[as:map]`](../conformance/ir/level-2/table-union.ir) select the promised alternative. A map position reads an entry, so `scores[i][1]` selects its value. No assignment can replace a set item, a map entry or any part of a key in place. A map value can be changed through its second tuple slot.

An ordinary index can also select a byte. A path through a union of bytes and an array or tuple can specify the byte alternative with `data[byte:index]` (`PathStep::Byte`). Both forms require the same bounds proof.

A **view step** `data[view:start:end]` selects the items or the text from `start` up to but excluding `end`, without a copy. Both bounds are saved when the [place is borrowed](../conformance/ir/level-3/view.ir), and a later step counts from the start of the view. An item can be written through a view of an array or bytes. The view itself cannot be replaced and its length cannot change.

An ordinary store from a place has value semantics, including nested records, arrays and tables. After `local second: { count: Int53 } = first`, assigning `second.count` leaves `first.count` unchanged. A plain argument to a borrowed parameter supplies a read-only view. A store from the parameter still produces an independent value.

#### Ownership and cleanup

The [ownership pass](lowering.md#5-ownership) of the lowering writes every transfer and every destruction. An engine never decides one.

##### Ownership modes

| Mode | Parameter | Local | Contract |
| --- | --- | --- | --- |
| Owned | `own x: T` | `local x: T` | Holds the only claim to its value. It can be moved, and [cleanup](#cleanup) can be registered on it. |
| Borrowed | `x: T` | `borrow x: T = place` | Reads storage owned elsewhere. A local borrow also writes through to its owner when that owner can be written. |
| Mutable | `mut x: T` | `mut x: T = module 0` | Shares the storage of a caller's argument or of an [exposed module value](../conformance/ir/level-3/mutable-module.ir). Every write is visible to its owner, also when the call fails. |
| View | | `view x: T = place` | A read-only observation in another type, such as [a record with fewer fields](../conformance/ir/level-3/project.ir). The source keeps its obligations, hidden fields included, and does not change while the view is read. |

##### Operands

| Operand | Contract |
| --- | --- |
| `copy(source)` | Store or pass an independent value. The source stays live. |
| `move(source)` | Transfer a value to storage, a result, a thrown error or an owning parameter. The source is a whole owned local, [one of its fields](../conformance/ir/level-3/partial.ir) or an item. It can also be [a `mut` parameter or a part of it](../conformance/ir/level-3/lent-parts.ir), which must be whole again when the function ends, throws or waits. Moving a field leaves its siblings readable, and the whole again once the field is assigned. Moving an item consumes its whole collection. References into what moved are dead. |
| `borrow(source)` | Lend a place for one call. A `mut` parameter requires it. In a `closure`, lend the place to [each call of that closure](../conformance/ir/level-3/mutable-capture.ir), which the checker keeps within the lifetime of the place. |
| `forward(source)` | Lend a callback to a parameter whose type does not declare its errors. A [failure of the callback](../conformance/ir/level-3/forward.ir) crosses the functions in between, with their handlers, and arrives at this call. |
| `gather(a, spread(more))` | Lend [separate places](../conformance/ir/level-3/variadic.ir) as the items of one array parameter. `spread` lends each item of a collection. |

An owning parameter accepts a constant, an explicit copy or a move. One call cannot borrow and move the same place, or two places that overlap. A number of fixed size, a Boolean or an enumeration given by its place is read before the move. The [cross-file example](../conformance/ir/level-3/ownership.ir) lends an array to `show` and then moves it through a function value. A move happens before entry into the callee, even if the callee throws. A failed call leaves its destination untouched.

An engine relies on these promises of the checker, which the validator does not test:

- Until a call ends, a lent place is written only through its parameter, and the place of the function value that it calls is not written.
- A task keeps no loan that a call has converted to another type once this call has ended (`CONC018`).
- A call never changes an index of the place that receives its result.
- A `mut` parameter never receives a [reference to nothing](#local-references).
- A callee writes a part of a `mut` parameter only when the lent place holds that part in the same type (`EF004`).
- A callee changes what a gathered item holds, never the item itself (`EFF016`). An empty array stored in the item is the change of `clear`: the array of the caller loses its items.
- No task calls a function that a call lent with `forward`, not even through the callee (`E-ERR-3`).

##### Local references

A [local reference](../conformance/ir/level-3/borrowed-places.ir) binds a path into another local. Indices are evaluated once, inline fields keep their location when the enclosing record is replaced, and borrowing a reference saves its current location. [Reseating](../conformance/ir/level-3/reborrow.ir) changes indices along the same owner and projection. An [explicit payload type](../conformance/ir/level-3/payload.ir) can select `T` from a slot of type `T?` on a proof of presence.

A [guarded borrow](../conformance/ir/level-3/optional-place.ir) evaluates its Boolean guard at binding time. On a miss it designates no place and reads as `none`. The bounds promise applies only on a hit. A write requires a proof of presence and obeys the stored type. A slot of type `T?` holding `none` still has a location.

##### References returned by a function

A function cannot return a borrow: its result is a value. It returns a **selection**, the path from an owner that both sides know. `select(owner, place)` builds it in the callee, where `place` lies below `owner`. `absent()` is the empty optional selection. `resolve item: T = owner from path` binds a borrow in the caller by applying the path to the caller's own place, and `reselect` does so for an existing reference. The [example](../conformance/ir/level-3/selection.ir) writes an item of the caller's array through the result of `pick`.

The owner of `select` and that of `resolve` are the same storage: an argument lent to the callee, or a module value that both share through `mut x = module 0`. A [copy of a module value](../packages/ir/tests/invalid/Ownership/selection-in-copy.ir) cannot be an owner. An engine can therefore represent a selection by indices and keys or by an address. It stays valid only as long as the checker says and is never printed, compared or stored in a union.

##### Cleanup

| Statement | When the destructor runs |
| --- | --- |
| `defer_drop(x, f)` | At each exit of the block that holds the statement, when `x` still owns a value. The registrations of a block run in reverse order. |
| `drop(x, f)`, `drop_if_live(x, f)` | Now, which consumes `x`. Without `f`, no destructor runs. The conditional form does nothing when no value is left. It [ends early](../conformance/ir/level-3/defer.ir) the lifetime of a local with a registration. |
| `finalize(place, f)` | Now, on the previous content of a field, an item or a local that [the next statement replaces](../conformance/ir/level-3/replace.ir). The slot itself survives, with the references to it. |
| `defer_child(place, f)` | After the current destructor, last scheduled first. The engines keep a [list of pending children](../conformance/ir/level-3/children.ir) instead of calling deeper, so a chain of any length can be destroyed. The place is a field or an item of the parameter, or the alternative that a union holds. |

A destructor takes a single borrowing parameter of the exact type, returns `Void` and cannot throw. A value moved away on one path only needs no flag in the IR: `defer_drop` asks whether the local still owns a value. A live `none` is still a value.

#### Constants

| Constant | Text form | Type |
| --- | --- | --- |
| Integer | `42`, `-7` | Any integer range, enumeration or Fields mask that contains it |
| Arbitrary precision integer | `42n`, `-7n` | `BigInt` |
| Float | `2.0`, `0.1`, `1e21`, `-0.0`, `NaN`, `Infinity`, `-Infinity` | `Float64`, and `Float32` when it is a binary32 value |
| Boolean | `true`, `false` | `Boolean` |
| String | `"text"` | `String` |
| None | `none` | `None` or any union containing it |

A float constant stores the bits of a binary64 value. The two zeros are distinct constants. Every NaN has the same representation. A finite constant uses the shortest decimal digits that read back as the same value, with a decimal point or an exponent so the parser can distinguish it from an integer. The [text a program prints](#25-values) can differ.

A string constant uses the escapes `\\`, `\"`, `\n`, `\r`, `\t`, `\0` and `\u{…}` with one to six hexadecimal digits that name a Unicode character, never half of a surrogate pair: a lone surrogate comes only from an operation that cuts a pair. The printer writes a backslash, a double quote, a line feed, a carriage return, a tab and a null character with these escapes, and every other control character with `\u{…}`.

### 2.5 Values

A value is one operation. It is the right side of a declaration or of an assignment.

| Value | Text form | Operands | Result |
| --- | --- | --- | --- |
| Selection | `select(items, items[i])`, `select(items, guarded(found, items[i]))`, `absent()` | An owner and a place below it | The [path between them](#references-returned-by-a-function) |
| Use | `x`, `42` | Any type but `Void` and `Never` | The same type |
| Record | `record(a, b)` | One operand per field of the destination record, in order | A new record |
| Arguments | `arguments()` | None | `Array<String>` of the arguments after the program name, empty in tests |
| Module read | `module 0` | A position in the module table | The current value of the exposed local |
| Closure | `closure plus(base)` | A function identifier and the operands for a prefix of its parameters | The function with those values bound |
| Array or table | `array(a, b)`, `array()` | Zero or more operands fitting the destination item type | A new array, set or map |
| Key lookup | `key_index(scores, name)` | A set or map and a key | The zero-based position or `-1` if absent |
| Live slot | `is_live(pool, slot)` | A pool and an integer below its `walk` | Whether the slot holds an item |
| Slot | `slot_of(pool, pool[slot])` | A pool, and the place of one of its items | The slot of this item |
| Departures | `departures(pool, slot)` | A pool and an integer below its `walk` | How many items have left the slot, so `(slot, departures)` identifies an item for as long as the pool exists |
| Length | `length(items)`, `length(text)` | A plain array, table, byte sequence or string | `Integer<0, 281474976710656>` for the number of items, bytes or code units |
| Bound, walk | `bound(items)`, `walk(items)` | The same | The same number, read [to test an index or to go over the items](#36-reactivity). The `walk` of a pool counts its free slots too |
| Slice | `slice(items, start, end)`, `slice(text, start, end)` | A plain array, byte sequence or string and two integers with `0 <= start <= end <= length` | A value of the same type with the items, bytes or UTF-16 units from `start` up to but excluding `end` |
| To bytes | `to_bytes(items)` | An array of bytes | `Bytes` |
| Filled bytes | `filled_bytes(count, value)` | A nonnegative length and a byte | `Bytes` |
| To array | `bytes_to_array(data)` | `Bytes` | `Array<UInt8>` |
| Encode UTF-8 | `encode_utf8(text)` | `String` | `Bytes` |
| Decode UTF-8 | `decode_utf8(data)` | `Bytes` | String or position of the first invalid subsequence |
| Lossy decoding | `decode_utf8_lossy(data)` | `Bytes` | String with replacement characters |
| Tag | `tag(Shape.Circle, %0)`, `tag(Shape.Labelled, "north")`, `tag(Shape.Point)` | One operand for a member with data, zero otherwise | The destination alternative with this tag |
| Add, subtract, multiply | `add(a, b)`, `subtract(a, b)`, `multiply(a, b)` | Two integers or two floats of one type | The type of the operands for floats, the kind for integers |
| Percentage arithmetic | `add(a, b)`, `subtract(a, b)`, `multiply(a, b)` | Two percentages | Percentage |
| Scale | `multiply(a, b)` | A float and a percentage in either order | The float type |
| Divide | `divide(a, b)` | Two floats of one type or two percentages | Their float type or `Float64` for two percentages |
| Floating-point extrema | `minimum(a, b)`, `maximum(a, b)` | Two floats of one type or two percentages | Their type. NaN propagates and −0 precedes +0. |
| Floor division, floor remainder | `floor_divide(a, b)`, `floor_remainder(a, b)` | Two integers with `b != 0`, or two floats of one type | As for `add` |
| Power | `power(a, b)` | Two integers with `b >= 0`, or two floats of one type | As for `add` |
| Bits | `bit_and(a, b)`, `bit_or(a, b)`, `bit_xor(a, b)`, `bit_not(a)` | Fixed-width integers whose values fit the destination | The full integer type of the destination |
| Shift | `shift_left(a, b)`, `shift_right(a, b)` | Two fixed-width integers, `a` fitting the destination and `0 <= b < width` | The full integer type of the destination |
| Negate | `negate(a)` | An integer, a float or a percentage | The type of a float or percentage, the kind of an integer |
| Flag union and difference | `flag_union(a, b)`, `flag_difference(a, b)` | Two sets of the same Fields type | The same type, with the bits of `b` set or cleared in `a` |
| Flag membership | `flag_subset(a, b)` | Two sets of the same Fields type | Boolean, true when every bit in `a` is set in `b` |
| Flag bits | `flag_bits(a)` | A Fields value | An integer with room for every mask of that type |
| Flag names | `flag_names(a)` | A Fields value | `Array<String>` of selected dotted paths in bit order |
| To percentage | `to_percentage(a)` | An integer or a float | Percentage |
| Absolute percentage | `absolute(a)` | A percentage | Percentage |
| To float | `to_float(a)` | An integer, a `BigInt`, a float or a percentage | The float type of the destination, rounded to nearest |
| Parse integer | `parse_integer(text)` | `String` | `BigInt?` |
| Parse float | `parse_float(text)` | `String` | `Float64?` |
| To big integer | `to_bigint(a)` | A bounded integer | Its exact value as `BigInt` |
| To integer | `to_integer(a)` | A `BigInt` or a finite float already rounded to a whole value | The exact integer within the destination range, with one zero |
| Float function | `floor(a)`, `ceiling(a)`, `truncate(a)`, `round(a)`, `square_root(a)`, `absolute(a)` | A float | Its type |
| Float test | `is_nan(a)`, `is_finite(a)` | A float | Boolean |
| Not | `not(a)` | A Boolean | Boolean |
| Is | `is(value, String)` | A union operand and exactly one of its alternative types | Boolean |
| Equal, not equal | `equal(a, b)`, `not_equal(a, b)` | Comparable alternatives as described below, or either operand of type `None` | Boolean |
| Order | `less(a, b)`, `less_or_equal(a, b)`, `greater(a, b)`, `greater_or_equal(a, b)` | Two integers, two floats of one type, two percentages or two strings | Boolean |
| Concatenate | `concatenate(a, b)` | Two strings | String |
| Search | `includes(text, search)`, `starts_with(text, search)`, `ends_with(text, search)` | Two strings | Boolean |
| Case | `upper_case(text)`, `lower_case(text)` | A string | String |
| Whitespace | `trim(text)`, `trim_start(text)`, `trim_end(text)` | A string | String |
| Encoding queries | `utf8_length(text)`, `well_formed(text)` | A string | Integer byte count or Boolean, respectively |
| Segmentation | `code_points(text)`, `characters(text)` | A string | Array of `UInt32` or array of strings, respectively |
| Split | `split(text, separator)` | Two strings | Array of strings |
| Join | `join(items, separator)` | Array of strings and a string | String |
| Replace | `replace(text, old, new)`, `replace_all(text, old, new)` | Three strings | String with the first or all matches replaced literally |
| Pad | `pad_start(text, length, fill)`, `pad_end(text, length, fill)` | String, integer and string | String |
| Repeat | `repeat(text, count)` | String and a nonnegative integer | String |
| Position | `index_of(text, search)`, `last_index_of(text, search)` | Two strings | The first or last matching code unit offset, or `none`. The destination must admit both integers and `none`. |
| Unit at | `unit_at(text, index)` | A plain string and an integer with `0 <= index < length` | String: the code unit at the index, as a string of one unit |
| Code unit at | `code_unit_at(text, index)` | The same | `UInt16`: the code unit as a number, stored by the integer rule |
| Code point at | `code_point_at(text, index)` | The same | String: the code point that starts at the index, two units when the unit at the index is a high surrogate (`D800` to `DBFF`) followed by a low one (`DC00` to `DFFF`), else one unit |
| To text | `to_text(a)` | Any type with values, including records and unions | String |
| Observer | `observer()` | None | An [observer](#observers) without code |
| Source | `source()`, `source(people, items, item(0))` | None, or a [path](#sources) from a source | A new source, or another handle on an existing one. A path from `none` gives `none`. |
| Source among others | `source_among(%a, %b)` | Places of sources | A source for [a part of one of these places](#sources) |
| Call | `call name(a, b)`, `call @op(a, b)` | The arguments of the direct or indirect call | Its result, which is neither `Void` nor `Never` |

**A record takes its shape from the destination**, which must contain exactly one record alternative. If both an object and a tuple are possible, construct the record in a local of its own type first. Each operand fits its field as an argument fits a parameter. A constant must fit exactly. Build a nested record in its own local first.

**`tag` takes its data type from the destination.** Its operand follows the same store rule as a field of `record`.

**`is` tests only the kind.** For a tagged alternative this tests the full tag. For `x: Int8 | String`, `is(x, Int8)` tests for a number. `is(x, Int53)` is invalid because the type must match an alternative exactly. For `y: Enum { red, blue } | String`, `is(y, Enum { red, blue })` tests for a number in the same way. No range, membership or field check runs.

**Unions compare by their shared kinds.** At least one kind must be shared, and every shared pair must compare under its usual rule. Two integer ranges compare, but an integer and a float, or a `Float32` and a `Float64`, cannot compare even when both unions also contain `String`. Integer values compare by value even across the two storage kinds. Other values are equal if they hold the same kind and their contents compare equal. Thus `Int53?` and `String?` can be equal only when both hold `none`. Either operand of type `None` can always compare with the other.

**Two arrays compare equal** when they have the same length and their items compare equal in order. Item types follow the record field comparison rule at every depth, including for `not_equal`.

**Two tagged values compare equal** when they hold the same tag and their data compares equal. The shared-kind rule above applies to both equality operators. For example, two values of `Shape.Circle({ radius: Float64 }) | Shape.Point` holding different members compare unequal.

**A Fields value** enters a typed place as a nonnegative integer constant smaller than 2ⁿ for n paths. Two sets of the same type compare by mask. A printed set groups the selected paths by their common prefixes, so `5` in `Fields { read, nested.write, nested.execute }` gives `{ read, nested { execute } }`. Zero gives `{}`. The interpreter keeps a `u128` and a reference to the ordered paths. See the [shared program](../conformance/ir/level-1/flags.ir).

**An enumeration compares for equality** with the same enumeration or with an integer, including a constant. Both `equal` and `not_equal` compare the underlying numbers. In a [union with both numeric kinds](../conformance/ir/level-1/enumeration-numbers.ir) the two are different alternatives and never equal. Arithmetic, `to_float` and ordering require a prior store into an integer place. For example, `local number: Int53 = color` implements `Integer(color)`.

**Integer arithmetic is exact unless explicitly rounded.** `add`, `subtract`, `multiply`, `floor_divide`, `floor_remainder`, `power` and `negate` compute the mathematical result, then compare it with the range of the place that receives it. The operation says what happens outside the range.

| Text form | Outside the range |
| --- | --- |
| `add(a, b)` | Cannot happen: the checker proved it. No check is generated. The result goes to its place like any [integer value](#23-types): the interpreter verifies it there and writes, for example, `internal error: 128 is outside Int8 (function main of main.fa)`. |
| `add(a, b) or stop "Integer" at 5:6` | The program [stops](#33-stops). The text names the source type and gives the location of the operation. |
| `add(a, b) or wrap` | For destination `[lo, hi]` store `lo + (result − lo) mod (hi − lo + 1)` with a nonnegative remainder. This includes singletons and intervals that exclude zero. |
| `add(a, b) or saturate` | Clamp to the nearer endpoint of the destination range. |
| `add(a, b) or none` | An optional integer destination receives `none` on overflow and the exact integer otherwise. |
| `add(a, b) or round` | Only for `Int53`. Use JavaScript number arithmetic. Compute a mixed wide sum, difference, product, quotient or remainder exactly before converting the result to binary64. |

The [explicit variants](../conformance/ir/level-1/integer-policies.ir) apply the same bounds to a product of two `UInt128` values and to powers with a `UInt128` exponent. For `or saturate` and `or none`, a power with an exponent above 128 needs only the base and the parity of that exponent. Except for the bases zero and ±1, its magnitude exceeds every supported width. `or wrap` reduces each product modulo the interval width instead.

A rounded JavaScript `Integer` can leave the safe interval. Its finite value passes through calls, aggregates, comparisons, printing and further rounded arithmetic. An explicit guarded conversion, index or divisor still takes its failure branch. Before a store to a narrower or wide type the engines verify the required bounds. Before arithmetic that relies on an existing proof they require a safe operand. For a modular or mixed wide operation the rounded operand must fit a supported 128-bit type. Violating one of these assumptions or producing a non-finite integer stops with status 101 and `Integer outside the proven range`. This prevents a false proof such as inferring `i == 0` from `i = n - Integer.maxValue` in a branch where `n >= Integer.maxValue`, then indexing a one-element array.

**Integer floor division, remainder and power.** The quotient rounds towards negative infinity. The remainder is zero or has the sign of the divisor, and the quotient times the divisor plus the remainder gives the dividend. `power(0, 0)` gives 1.

The [checker](checker.md#512-integer-division-remainder-and-power) promises the right operand meets the condition in the table, with or without `or stop`. The validator rejects a constant that breaks it under `OperandTypes`. The interpreter verifies the value and reports a broken promise as an internal error (`zero divisor` or `negative exponent`, status 70).

**[Parsing numbers](../conformance/ir/level-1/parse-numbers.ir).** Both operations consume the whole UTF-16 input. They accept only ASCII text, with no whitespace, radix prefix or digit separators. The destination must be the exact optional type shown above. A malformed input gives `none`. Neither operation accepts an overflow suffix.

- `parse_integer` accepts an optional sign followed by one or more decimal digits. Leading zeros are allowed. The result is exact and the text `-0` gives the integer zero.
- `parse_float` accepts an optional sign and a decimal mantissa with at least one digit and at most one decimal point. Either side of the point may be empty. An optional exponent has `e` or `E`, an optional sign and one or more decimal digits. The special spellings are `NaN`, `Infinity`, `+Infinity` and `-Infinity`. The result rounds to binary64, preserving the sign of zero and overflowing to signed infinity.
- The interpreter charges the temporary ASCII text and the limbs of a parsed integer against the live memory budget. [The checker](checker.md#526-built-in-members) supplies the error data and the bounds of narrower integer conversions.

**[Big integers](../conformance/ir/level-1/arbitrary-integers.ir).** A constant is a signed decimal integer followed by `n`. The same arithmetic operations and comparisons apply to two `BigInt` operands, with the same nonzero divisor and nonnegative exponent requirements. `negate` and every integer arithmetic operation on them yield a `BigInt` and take no overflow suffix. A bounded integer must first go through `to_bigint`. `to_float` rounds the exact value and `to_text` writes decimal digits without the suffix. The interpreter shares immutable values and accounts for their size against its memory limit. It reserves the result before exponentiating and handles the bases zero and ±1 directly for arbitrary exponents.

`to_integer` requires a plain integer destination. The source must have a proven finite whole value in its range. Rounding and the `ArithmeticError` path occur before this operation. The interpreter verifies the proof, like a checked index. An overflow suffix here violates `OverflowOnArithmeticOnly`.

**[Bit operations](../conformance/ir/level-1/bits.ir)** use the width and signedness of the destination, which must be a whole integer type. They keep the low bits of the word. A right shift extends its sign for a signed word and fills with zeros otherwise. The validator checks constant shift amounts and trusts the proof of every other amount. The interpreter verifies the proof. Only `Int53` admits `or stop`, to check the JavaScript bound after a signed 64-bit operation.

**Float arithmetic** rounds each operation separately to the nearest binary64 value, with ties to even. A multiply followed by an add has two roundings. Overflow gives an infinity. Division by zero gives a signed infinity or NaN, including `1.0 / -0.0` giving `-Infinity` and `0.0 / 0.0` giving `NaN`. No float operation takes `or stop`. For `/` on integers the lowering applies `to_float` to each operand before `divide`. The conversion rounds to nearest with ties to even and is exact throughout `Int53`.

**A `Float32` operation is the `Float64` operation on the same values, rounded to the nearest binary32 value**, ties to even, where its destination is a `Float32`. For `add`, `subtract`, `multiply` and `divide` this is exactly the binary32 operation, since binary64 has more than twice the digits of binary32 and the double rounding is harmless, so a native engine may use its 32-bit instructions. For `floor_divide`, `floor_remainder` and `power` it is the definition. `to_float` rounds the same way: an integer goes through `Float64` first, exact for `Int53`, then to the `Float32` of its destination. `negate` is exact. So `multiply(single, 2.0)` stored in a `Float32` is `3.4028234663852886e38 * 2` rounded: `Infinity`. Decided by Fable on 2026-12-20.

**Percentages** use binary64 operations on their fractions. `to_percentage` takes the nearest binary64 value and divides it by 100. `to_float` reads the fraction, rounded once for a `Float32` destination. Comparisons follow the same rules as for floats. A [percentage](../conformance/ir/level-1/percentages.ir) prints as the fraction multiplied by 100, rounded to 15 significant decimal digits with ties away from zero, read back and printed as a `Float64`, then followed by `%`.

**Float floor division and remainder** follow the rule of the integers and are computed together, by this exact sequence of binary64 operations, `%` being the exact remainder of the truncated division (C's `fmod`, Rust's and JavaScript's `%`):

```
remainder = left % right
quotient = (left - remainder) / right
if remainder != 0 and (remainder < 0) != (right < 0):
    remainder = remainder + right
    quotient = quotient - 1
else:
    remainder = remainder + 0
floor = floor(quotient)
if quotient - floor > 0.5:
    floor = floor + 1
```

`floor_divide` gives `floor` and `floor_remainder` gives `remainder`. The quotient comes from the remainder, not from `floor(left / right)`: `1.0 / 0.1` rounds up to `10.0`, while `0.1` goes 9 times into `1.0` and leaves `0.09999999999999995`. So `floor_divide(1.0, 0.1)` is `9.0`, and the quotient times the divisor plus the remainder gives the dividend back within rounding. The last two lines round a quotient that the subtraction and the division left a hair beside its integer. A zero divisor, an infinite dividend or a NaN operand gives NaN for both, by the operations themselves; `floor_divide(-1.0, Infinity)` is `-1.0` and its remainder `Infinity`. A zero remainder is the positive zero, as for integers. A zero quotient keeps the sign these operations give. The right operand has no condition, as a constant too.

**Float power** is the power of ECMAScript (`Math.pow`). It differs from C's `pow` in two cases, which give NaN: a NaN exponent, even for a base of 1, and a base of 1 or -1 with an infinite exponent. An exponent of zero gives 1 for every base, NaN included.

**The functions of one float give the same bits on every engine.** `floor`, `ceiling` and `truncate` round to an integer towards negative infinity, positive infinity and zero. `round` rounds to the nearest integer, a half away from zero: `round(2.5)` is `3.0` and `round(-2.5)` is `-3.0`, which is not JavaScript's `Math.round` (`-2`). `absolute` clears the sign. Each of them is exact and keeps the sign of a zero (`ceiling(-0.5)` and `round(-0.2)` are `-0.0`), NaN and the infinities go through, and a value beyond 2^52 is already an integer. `square_root` is the correctly rounded root of IEEE 754, the instruction of every processor: `square_root(-0.0)` is `-0.0`, a negative value gives NaN. `is_nan` and `is_finite` test the value. The rule of `Float32` holds as it is: every result but the root is already a value of the operand's type, and the root is rounded. No float function takes `or stop`. Decided by Fable on 2026-12-20.

**The elementary functions are the platform's.** Power today, and later the exponential, the logarithm and trigonometry, take the function of the engine, and the rounding of an inexact result may differ between engines: JavaScript engines themselves do not agree on an inexact power, so no rule here can make two engines agree. The conformance programs use powers whose result is exact (`2.0 ** 10.0`, `0.5 ** 3.0`, `2.0 ** -1.0`, `4.0 ** 0.5`, `10.0 ** 2.0`) and the special cases. Decided by Fable on 2026-12-20.

**Float comparisons** follow IEEE 754. The two zeros compare equal. With either operand NaN, only `not_equal` is true.

**A string is a sequence of UTF-16 code units**, as a JavaScript string is. Half of a surrogate pair alone, a **lone surrogate**, is a value a string can hold: `unit_at`, `code_point_at` and `slice` give one when they cut a pair, and `concatenate` of the two halves gives the pair again. `length` counts code units: `length("😀")` is 2.

**[String search](../conformance/ir/level-1/string-search.ir)** matches consecutive code units, including a single half of a surrogate pair. Overlapping matches count. An empty search occurs at every boundary, including the end, so the first position is zero and the last is the length. The interpreter compares slices of code units. JavaScript uses its string methods and changes the negative result of a failed search to `undefined` before any integer conversion.

**Strings compare by UTF-16 code unit.** `less("\u{10000}", "\u{FFFF}")` is true, because the first code unit of U+10000 is `D800`. A lone surrogate compares as the unit it is.

**An index into a string is proven**, like an [index into an array](#24-operands-and-constants): `unit_at`, `code_unit_at` and `code_point_at` promise `0 <= index < length`. The validator trusts it, the other engines too, and the interpreter verifies it at each operation: `internal error: index 3 is outside a string of 3 code units (function main of main.fa)`, status 70. A unit of a string is a new string and not a place, since a string has no assignment of a unit.

**[Table keys](../conformance/ir/level-2/table-lookup.ir)** use SameValueZero recursively. Both zeros match and a NaN matches another NaN. Construction processes operands in order. A duplicate leaves a set unchanged and replaces the pair at its existing position in a map. Two tables of the same type compare by size and matching keys, independent of order. Map values use ordinary equality unless the map itself occurs inside a key.

**Functions** have no equality operation. An optional function still supports a test against `none`. The IR prints a function as `<function>`. Fa rejects printing a function directly.

**`none` equals only `none`.** Two `none` are equal, a value and `none` are not, and two values compare as their type does. The lowering writes `x is none` as `equal(x, none)`.

**Records compare field by field.** One operand type must accept the other, in either direction, with the usual allowance for `none` beside any value. Both `equal` and `not_equal` use the fields of the accepting type at every depth. For example, `equal(superHuman, human)` compares just the names when `human` has type `{ name: String }`. An integer outside the other field's range or an absent value beside a present one compares unequal. A comparison makes no promise that either value fits in the other's type.

Two records are equal when all the selected fields are equal. The empty object compares equal to every present object. A NaN in a compared field makes a record unequal even to itself. An absent optional record compares like any other `none`.

**To text** gives the decimal digits of an integer with a leading `-` when it is negative, `true` or `false` for a Boolean, the string itself for a string, and `none` for `none`. An enumeration gives the member name without quotes, even inside a record or tuple, as in `{ color = red, size = 3 }` and `(green, "text")`. A union gives the text of the alternative held, including the quotes for a string inside a record or tuple.

A record of exactly `{ start: Int53?, end: Int53?, includesEnd: Boolean }`, or the same shape with two `NativeInteger?` endpoints, prints as a [range](../conformance/ir/level-1/range-printing.ir). The endpoints flank `..`. An absent endpoint contributes no text. A present end with `includesEnd` true adds `=` immediately before the end. Equality still compares all three fields.

An ordinary record prints the fields of the operand type in their declared order as `{ x = 1, y = 2 }`, or `{}` when empty. Each field uses its own printed form, including nested records. Inside a record a string has double quotes. A backslash, double quote, line feed, carriage return, tab and null character become `\\`, `\"`, `\n`, `\r`, `\t` and `\0` respectively. Every other character stays as it is, a lone surrogate too: `to_text` of `{ half: String }` holding one gives a string that holds it. Thus `{ name = "none", point = { x = 1 }, label = none }` distinguishes a string from an absent value. A tuple prints its items in order between parentheses, separated by `, `, each as a field prints: `(1, "one", (2, none), { x = 3 })`.

An array, set or map prints its items in order as fields between brackets, separated by `, `, as in `[]`, `[1, 2, 3]` or `["Ada", "Grace"]`. This form also applies inside another value.

An ordinary tagged value prints its full tag everywhere, omitting the leading dot of a root member and the declaration number `%number` that distinguishes duplicate labels. Object data follows a space, as in `Shape.Circle { radius = 1.5 }`. Other data prints as a field in parentheses, as in `Shape.Labelled("north")`, `Id.User(12)` and `Shape.Pair((1, "one"))`. A member without data prints just `Shape.Point`.

A **transparent tag**, written `Entry.Word(= String)` or `Entry.Dot(= { x: Int53 })`, prints only its data, keeping the surrounding context. A string therefore takes quotes inside a record or array. Construction, tests, equality and data paths still use the full tag. Stores require matching transparency for each shared tag.

For a float, `to_text` and both console calls give JavaScript's `String(value)`. Both zeros print as `0`. Other finite values use the shortest digits that read back as the same value, choosing the closest decimal and breaking ties toward the even last digit. A magnitude from 10⁻⁶ inclusive to 10²¹ exclusive prints in decimal without a trailing `.0` (`2`, `0.30000000000000004`). Other magnitudes use a signed exponent (`1.5e-7`, `1e+21`). The remaining values print as `NaN`, `Infinity` and `-Infinity`.

A `Float32` prints the first of its roundings to 1, 2, … 9 significant digits that reads back as the same `Float32`, printed as that `Float64` prints: `0.1` and not `0.10000000149011612`, `3.4028235e+38`, `1e-45`. A rounding is the correctly rounded decimal of the exact value with ties away from zero, which is what JavaScript's `toPrecision` gives: `131072.125` prints `131072.13`. Reading back goes through the `Float64` nearest to the decimal, then the nearest `Float32`, as `Math.fround(Number(text))` does. The type of the place decides the form: the same value stored in a `Float64` prints `0.10000000149011612`. Decided by Fable on 2026-12-20.

There is no `and`, no `or` and no conditional value. Each one is an `if` that assigns a local, because its right side is evaluated only on one path.

### 2.6 Statements

| Statement | Text form | Meaning |
| --- | --- | --- |
| Expose | `expose count as module 0` | Associate the entry local with this module value for subsequent reads. |
| Declare | `local x: Type = value`, `local x: Type` | The local starts to exist in the current block, with a value or without one. |
| Borrow | `borrow item: Int53 = items[i]` | Declare an alias and capture the indices of its owner path. |
| Guarded borrow | `borrow item: Int53? = guarded(found, items[i])` | Bind the place only when `found` holds. |
| Reborrow | `reborrow item = items[j]`, `reborrow item = guarded(found, items[j])` | Select a new location for this alias. Earlier aliases keep their location. |
| Clear reference | `reborrow item = none` | Remove the designation of an optional reference. Its owner stays unchanged. |
| Resolve | `resolve item: Int53 = items from path`, `reselect item = items from path` | Declare or reseat an alias by applying a [selection](#references-returned-by-a-function) to an owner. |
| Drop | `drop(x)`, `drop(x, finish)`, `drop_if_live(x)`, `drop_if_live(x, finish)` | Optionally call a destructor and consume the value. The conditional form skips an uninitialized or consumed local. |
| Register cleanup | `defer_drop(x, finish)`, `defer_child(node.next, finish)` | Destroy a local at the exits of its block, or a child after the current destructor. See [cleanup](#cleanup). |
| Finalize | `finalize(data.item, finish)` | Destroy a content whose slot survives. |
| Assign | `x = value`, `line.start.x = value` | Evaluate the value, then replace only the designated place. A field or item assignment requires a local that already holds a value. |
| Call | `call name(a, b)`, `call @op(a, b)` | Call a function returning `Void` or `Never`. A call returning `Never` ends the path. |
| Blocking call | `block name(a, b)`, `block @op(a, b)` | Call a function that can wait, and [keep the thread](#blocking-calls) until it ends. Also a value. |
| Detached start | `start name(a, b)` | [Start a task](#35-tasks) without a handle. Its function returns nothing and cannot fail. |
| Detached action | `act name(copy(w), b)` | [Give the call to a worker](#actions-of-a-worker), without a handle. Its outcome is dropped. |
| Read | `read(people, items, item(0), "name")` | The observer that runs depends on this part of the [source](#sources). |
| Change | `change(people, length)` | What depends on this part of the source is out of date. |
| Register drain | `defer_drain()` | At each exit of the outer block of an entry, run the [pending blocks](#when-pending-blocks-run) and wait for the [detached tasks](#the-end-of-a-program) before the drops registered earlier. |
| If | `if c { … } else { … }` | Run one of the two blocks. `c` is a Boolean operand. An empty `else` is not written. |
| Loop | `loop @0 { … }` | Run the block again and again. Only a `break` targeting this loop resumes execution just after it. |
| Parallel loop | `loop @0 parallel(i to end) { … }`, `loop @0 parallel(i through last, threads) { … }` | The same loop, whose rounds can [run at the same time](#parallel-loops). |
| Break | `break @0` | Leave the enclosing loop that has this label. |
| Continue | `continue @0` | Start the next round of the enclosing loop that has this label. |
| Return | `return x`, `return` | Leave the function, with its result when it has one. |
| Assertion failure | `assertion_failed "a < b"(a, b) at 5:3` | Report the condition, evaluated operands and location. End this program or test. |
| Stop | `stop "assertion failed" at 5:3` | [Stop](#33-stops) the program with this reason, at this line and column of the source. |
| Throw | `throw x`, `throw "empty"` | [Fail](#34-failures) with the operand as the error. It ends its path, as `return` does. |
| Do … catch | `do { … } catch error: Type { … }` | Run the first block. When it fails, the local `error` receives the error and the second block, the **handler**, runs. |

A loop label is unique in its function. A `while` of the source is a loop that starts with the test and a `break`.

A direct call names a function of the program or a **built-in**. An indirect call names a local of function type after `@`. Built-ins form a closed list.

| Built-in | Text form | Arguments | Effect |
| --- | --- | --- | --- |
| Console log | `call console.log(a, b)` | Any number of operands accepted by `to_text` | Writes the text of each argument, separated by one space and followed by a line feed, to the standard output |
| Console error | `call console.error(a, b)` | The same | The same, to the standard error |
| Table put | `call table.put(items, item)` | A set or map place and an item | Inserts or replaces as in construction. Returns `true` only for a new key. |
| Table take | `call table.take(items, index)` | A set or map place and a valid integer position | Removes and returns that item, shifting later items down. |
| Array push | `call array.push(items, value)` | An array place and an item | Appends the item and returns `Void` |
| Append | `call array.append(items, source)` | An array or pool place, and another place that holds an array, a table or bytes, read, copied or moved | Adds every item of the source in its order, converted as by a push, and returns `Void`. A pool takes the free slots first. The items move with a moved source |
| Array room | `call array.reserve(items, count)` | An array place and an integer | Makes room for this many more items, in one block that doubles at least. The items stay the same, and an engine can ignore it |
| Pool add | `call pool.add(pool, value)` | A pool place and an item | Puts the item in the slot freed last, or in a new one, and returns the slot |
| Array insert | `call array.insert(items, index, value)` | An array place, an integer from zero through the length and an item | Inserts the item at the index, shifting later items up, and returns `Void` |
| Array delete | `call array.delete(items, index)` | An array place and an integer index below the length and at least zero | Removes the item, shifting later items down, and returns `Void`. A pool frees the slot instead |
| Array take | `call array.take(items, index)` | As for `delete` | Removes the item as `delete` does and returns it with the item type |
| Array pop | `call array.pop(items)` | An array place | Removes and returns the last item, or gives `none` when empty. The result adds `None` to the item type unless already present. |
| Array exchange | `call array.swap(items, i, j)` | An array place and two valid indices | Exchanges two items, which may be the same, without a copy and returns `Void` |
| Array reversal | `call array.reverse(items)` | An array place | Reverses the initialized items and returns `Void` |
| Array sort | `call array.sort(items)` | An array place with ordered items | Stably sorts the initialized items and returns `Void` |

| Task wait | `call task.wait(t)` | A task place | Waits until the task has ended, for any reason |
| Task test | `call task.is_cancelled(t)` | A task place | Whether a cancellation ended the task |
| Task result | `call task.result(t)` | A task that has ended and was not cancelled | Takes its result, or fails with its error. The handle stays, without an outcome. |
| Task cancel | `call task.cancel(t)` | A task place | [Cancels](#cancellation) the task |
| First end | `call task.first(tasks)` | A place holding an array of tasks, at least one | Waits for one of them to end. Gives the position of the one that ended first. |
| First failure | `call task.first_failed(tasks)` | A place holding an array of tasks | Waits for one of them to fail or to be cancelled. Gives the position of the first one, or -1 once all have succeeded. |
| Begin | `call task.begin(t)` | A task place | Gives its turn at once to a task that stands in a [queue](#turns): one that has just started runs to its first wait, inside the current turn |
| Yield | `call task.yield()` | None | Lets the other tasks that are ready run |
| Ticket | `call task.ticket()` | None | Gives the number of the next wait of this task, which no other wait has |
| Park | `call task.park(ticket)` | A ticket of the task that runs | Waits until a wake with this ticket, or a [cancellation](#cancellation) |
| Wake | `call task.wake(ticket)` | A ticket | Makes the task that waits with it [ready](#turns). Does nothing when no task does |
| Turn | `call task.turn()` | None | Does it when the turn has lasted too long |
| Closing | `call task.is_closing()` | None | Whether the [drain](#the-end-of-a-program) of the entry has ended |
| Sleep | `call time.sleep(ms)`, `block time.sleep(ms)` | An integer | Waits for this number of milliseconds, zero when it is negative |
| Watch | `call observer.watch(w, move(f))` | The place of an [observer](#observers) without code, and a `Function<(): Function<(): Void>?>` | Gives the observer the code of a `watch` block and runs it |
| Derive | `call observer.derive(d, move(f))` | The same place, and a `Function<(): Boolean>` | Gives the observer the code that computes a derived value |
| Refresh | `call observer.refresh(d)` | The place of the observer of a derived value | Brings the value up to date. The observer that runs depends on it. |
| End | `call observer.end(w)` | The place of an observer | [Ends](#observers) it |
| Worker read | `call worker.read(w, "available")` | A worker and a field that it [shows](#actions-of-a-worker) | Gives what the last action known here left in the field. The observer that runs depends on it. |

`task.wait`, `task.first`, `task.first_failed`, `task.yield`, `task.park`, `task.turn` and `time.sleep` can wait, as an async function can. The operations on tasks go through a place and leave the handle in it, so its owner still drops it on every exit. The same holds for an observer.

**A built-in can change its first argument.** The array and [table calls](../conformance/ir/level-2/table-update.ir) write through that place as an item assignment does. The place can cross a union and promises the selected collection at the end. The other arguments are read before the change. As with an index step, the interpreter verifies each promise, including the bounds of `slice`, and reports a broken one as an internal error (status 70).

#### Parallel loops

`parallel(i to end)` after the label of a loop names the local that counts its rounds and the one that holds the first number after them. `through` replaces `to` when the end is the last number, and a third local can ask for a number of threads. Zero leaves the choice to the engine.

The mark promises that the rounds don't depend on each other: the same body, run with any other pair of numbers in these two locals, does the rounds between them. The validator checks the form (`ValidParallel`), and the [loans pass](lowering.md#rounds-of-a-parallel-loop) checks the promise. An engine that ignores the mark runs a correct program. [This program](../conformance/ir/level-7/parallel-rounds.ir) shows both forms.

An error that leaves a round is the one of the first round that fails.

### 2.7 Text form

The text form is the language of the tests, of the dumps and of the bug reports. Printing a program then parsing the text gives the same program, with the declarations and the layouts numbered in the order of the text.

```
program    = { "layout" number "=" type | "module" number ":" type } { "file" string | "entry" function_name | test | function }
test       = "test" [ "only" | "skip" ] string function_name location
function   = [ "async" ] "function" function_name "(" [ parameter { "," parameter } ] ")" ":" type [ "throws" type ]
             ( block | "foreign" foreign )
foreign    = "symbol" identifier "(" [ passing { "," passing } ] ")" | ( "read" | "write" | "copy" | "text" ) "(" "value" { "," "value" } ")"
           | "offset" "<" type ">" "(" "value" "," "value" ")"
passing    = "value" | "address" | "items" | "text" | "code" function_name
parameter  = [ mode | "mut" "shared" ] [ "followed" | "live" ] name ":" type
mode       = "own" | "mut"
block      = "{" { statement } "}"
statement  = "expose" name "as" "module" number
           | ( "local" [ "state" ] | "static" | "mut" | "view" ) name ":" type [ "=" value ]
           | "borrow" name ":" type "=" reference
           | "reborrow" name "=" ( reference | "none" )
           | ( "resolve" name ":" type | "reselect" name ) "=" place "from" operand
           | ( "drop" | "drop_if_live" ) "(" name [ "," function_name ] ")"
           | "defer_drop" "(" name "," function_name ")"
           | ( "defer_child" | "finalize" ) "(" place "," function_name ")"
           | "defer_drain" "(" ")"
           | ( "read" | "change" ) source_path
           | place "=" value
           | ( "call" | "block" ) callee "(" [ operand { "," operand } ] ")"
           | start
           | "if" operand block [ "else" block ]
           | "loop" label block
           | "break" label | "continue" label
           | "return" [ operand ]
           | "assertion_failed" string "(" operand [ "," operand ] ")" location
           | "stop" string location
           | "throw" operand
           | "do" block "catch" name ":" type block
value      = operand
           | "arguments" "(" ")"
           | "module" function_name "(" ")"
           | "closure" function_name "(" [ operand { "," operand } ] ")"
           | "select" "(" place "," reference ")" | "absent" "(" ")"
           | "key_index" "(" operand "," operand ")"
           | ( "is_live" | "slot_of" | "departures" ) "(" operand "," operand ")"
           | "is" "(" operand "," type ")"
           | "tag" "(" tag [ "," operand ] ")"
           | "array" "(" [ operand { "," operand } ] ")"
           | ( "length" | "bound" | "walk" ) "(" operand ")"
           | "observer" "(" ")"
           | "source" ( "(" ")" | source_path )
           | "source_among" "(" place { "," place } ")"
           | "slice" "(" operand "," operand "," operand ")"
           | "record" "(" [ operand { "," operand } ] ")"
           | operation "(" operand { "," operand } ")" [ overflow ]
           | ( "call" | "block" ) callee "(" [ operand { "," operand } ] ")"
           | start
source_path = "(" place { "," ( string | "length" | "items" | "item" "(" operand ")" | "present" ) } ")"
start      = ( "start" | "act" ) function_name "(" [ operand { "," operand } ] ")" [ "finalize" function_name ]
overflow   = "or" ( "stop" string location | "wrap" | "saturate" | "none" | "round" )
location   = "at" [ string ] number ":" number
place      = name { "." field_name | "[" ( index | "byte:" index | "contents" | tag ) "]" | shared
                  | "[view:" index ":" index "]"
                  | "[as:array]" | "[as:set]" | "[as:map]" }
index      = integer | [ "@" ] name
shared     = "[" tag "|" tag { "|" tag } "]." field_name
reference  = place | "guarded" "(" operand "," place ")"
operand    = ( "copy" | "move" | "borrow" | "forward" ) "(" place ")"
           | "gather" "(" [ item { "," item } ] ")"
           | [ "@" ] place | integer [ "n" ] | float | "true" | "false" | "none" | string
item       = place | "spread" "(" place ")"
float      = integer "." number [ exponent ] | integer exponent | "NaN" | "Infinity" | "-Infinity"
exponent   = "e" [ "+" | "-" ] number
type       = alternative { "|" alternative }
alternative = ( named_type | enumeration | flags | array_type | table_type | function_type | task_type | cell_type | record_type | tuple_type | tagged
              | recursive | selection ) { "?" }
recursive  = "Rec" "<" number ">"
selection  = ( "Selection" | "OptionalSelection" ) "<" type "," type ">"
tagged     = tag [ "(" [ "=" ] type ")" ]
tag        = "." identifier | identifier "." identifier { "." identifier } [ "%" number ]
enumeration = "Enum" "{" [ identifier { "," identifier } | pinned { "," pinned } ] "}"
pinned     = identifier "=" integer
flags      = "Fields" "{" [ flag_path { "," flag_path } ] "}"
flag_path  = identifier { "." identifier }
array_type = ( "Array" | "GrowingArray" | "Pool" | "Columnar" ) "<" type ">" | "InlineArray" "<" type "," integer ">"
table_type = "Set" "<" type ">" | "Map" "<" type "," type ">"
function_type = "Function" "<" [ "async" ] "(" [ input_type { "," input_type } ] ")" ":" type [ "throws" type ] ">"
task_type  = "Task" "<" type [ "throws" type ] ">"
cell_type  = "Cell" "<" type ">" | "Worker" "<" string "," type ">"
input_type = [ mode ] [ "followed" ] type
record_type = "{" [ field { "," field } ] "}"
tuple_type = "(" type { "," type } ")"
field      = [ "state" ] field_name ":" type
field_name = [ "#" ] identifier
named_type = "Observer" | "Source" | "Pointer" | "Float32" | "Float64" | "BigInt" | "Percentage" | "Boolean" | "String" | "Bytes"
           | "None" | "Void" | "Never" | ( "Integer" | "WideInteger" ) "<" integer "," integer ">" | range name
name       = identifier [ "." number ] | "%" ( identifier | number )
function_name = identifier | "%" ( identifier | number )
label      = "@" number
callee     = function_name | "@" name | "console.log" | "console.error"
           | "table.put" | "table.take"
           | "array.push" | "array.append" | "array.reserve" | "array.insert" | "array.delete" | "array.take" | "array.pop"
           | "array.reverse" | "array.sort" | "array.swap" | "pool.add"
           | "task.wait" | "task.is_cancelled" | "task.result" | "task.cancel" | "task.first"
           | "task.first_failed" | "task.begin" | "task.yield" | "task.ticket" | "task.park" | "task.wake"
           | "task.turn" | "task.is_closing" | "time.sleep"
           | "observer.watch" | "observer.derive" | "observer.refresh" | "observer.end" | "worker.read"
```

An `identifier` is ASCII letters, digits and `_`, not starting with a digit. A `number` is decimal digits, an `integer` a number with an optional `-` before it. A `string` stands on one line, with the escapes of [constants](#24-operands-and-constants).

An enumeration either gives every member a value or leaves them all implicit. Implicit values start at zero and count up in declaration order. The printer omits all values exactly when each equals its position, even if the text pinned them. The empty `Enum { }` parses so the validator can report `ValidEnumeration`. A member constant is an integer, as in `local color: Enum { red, green, blue } = 2`.

A tag is one token. A place is one token, its brackets included. In `point.1.x` the digits belong to the local `point.1` and the field is `x`. In `pair.1[0]` the local is `pair.1` and the step selects the first item. A tuple type of one item parses, for the validator to refuse it. In an operand, `@` explicitly marks a place read. The printer uses it on operands only for `@NaN` and `@Infinity`, so a function may use both a named float constant and a local of the same name.

A `file` line applies to the functions after it. A comment starts with `--` and ends with the line. A statement whose second word is `=` is an assignment, so a local can be named `local`, `call`, `file` or `entry`. One statement stands on one line, indented with one tab per block. An empty block is `{` then `}` on the next line.

The printer writes the `file` line of the first function, the `entry` line, an empty line, then the functions separated by an empty line. A function whose file differs from the file of the function before it is preceded by its `file` line.

The parser accepts any spacing and any order of the lines the grammar allows, with two limits: `return` takes its operand from its own line, and blocks nest at most 512 deep (`BoundedNesting`). The line and the column of an error count from 1, the column in characters. It needs one `entry` line, and a `file` line above the first function.

## 3. Meaning

### 3.1 Running a function

The statements of a block run in order. A local declared without a value has no value until an assignment gives it one. A local declared in the block of a loop is new at each round.

A function without captures can be `static`, as in `static %0: Function<(): String> = closure show()`. Its place [lasts as long as the program](../conformance/ir/level-6/static-functions.ir), so an [observer](#36-reactivity) that a call leaves can still look at it after the end of the function that declares it. Nothing replaces, moves or drops it.

**[Closures](../conformance/ir/level-2/closures.ir)** bind their operands once using the corresponding parameter types. Calling `@op` retrieves the target and supplies the saved values before the written arguments. A function reference is a closure with an empty capture list. Returns, failures and calls returning `Never` follow the same rules as direct calls.

**[Module values](../conformance/ir/level-2/module-values.ir)** belong to one run of an entry. The header declares each one with its type, as in `module 0: Int53`. The entry gives a value to an ordinary local, then exposes it. Each `module 0` reads the local at that moment. Later assignments are visible to later reads. A previously read copy keeps its value.

### 3.2 Output

`console.log` and `console.error` write UTF-8. A lone surrogate has no UTF-8 encoding, so every output writes U+FFFD (`�`, the bytes `EF BF BD`) in its place: both consoles, alone, inside a record, a tuple or an array, and the `error:` line of an error that leaves the entry. Only the output replaces it: `to_text` and `concatenate` keep the units as they are. Bun and Node write the same bytes.

A program that cannot write, to a closed pipe for example, ends with the status 1.

### 3.3 Stops

A stop ends the program. The engine writes its reason and location to standard error, then exits with the status 101. No statement runs after it.

```
stop: integer overflow: 9007199254740992 doesn't fit in Integer
  at main.fa:5:6
```

The first line holds the exact mathematical result and the type name of the operation. The second holds the file, line and column of the operation. An engine that computes with rounded numbers computes this result again exactly to print it. For a power outside signed 128 bits, every engine prints the exact expression with the values of the operands, such as `2 ** 9007199254740991`. Its decimal expansion could exceed the memory of the engine.

A `stop` statement writes its reason as it is, then its place:

```
stop: assertion failed
  at main.fa:5:3
```

The reason is a text that the lowering chooses. An engine prints it and never reads it.

An `assertion_failed` reports the original condition and a single value or the failing pair. Strings use the same quotes as in records. The engine exits with 101 for an ordinary program or 1 for a test entry, including failures in helpers called from that test. A Fa `catch` cannot intercept this exit.

```
stop: assertion failed: a < b
  left: 7
  right: 3
  at main.fa:5:3
```

The status says what the program did, whether or not the message could be written: a stop is 101 and an internal error is 70 even when the standard error is closed.

**The limits of the engine.** Two stops come from the engine and not from an operation of the program:

```
stop: stack overflow
```

when calls nest deeper than the engine accepts, and

```
stop: out of memory
```

when the values of the program need more memory than the engine accepts. Each one is a single line on the standard error, then the status 101. There is no place: where the limit is reached depends on the engine, not on the program, so no two engines could agree on it.

A limit is the engine's own and is not a rule of the language. A conformance program reaches one without depending on its value: it recurses or grows a string or an array without end.

| Engine | Stack | Memory |
| --- | --- | --- |
| Interpreter | 20,000 open blocks, the body of a function included: a call nested in ten blocks costs eleven levels. A blocking call and a cancellation run inside the task that asks for them, and the code of an observer inside what asks for it, so their blocks count with those around them. | 128 MiB of live strings (two bytes per code unit), large integers, record field slots, array and byte sequence item slots and locals of the open calls. A string, record or array allocation is counted once until its last holder drops it. A write to a shared record or array counts each new allocation along the path. The locals of a call are counted while it runs, or while its task waits. Each task counts until its handle is gone, each observer too, and the source of a part as long as something reads this part or has a handle on it. The stop comes before the allocation. |
| JavaScript | The host throws a `RangeError` (`Maximum call stack size exceeded`). | The host throws a `RangeError` (`Out of memory`): Bun does it for a string longer than 2^31 − 1. |

The JavaScript catches these errors around the entry of the program: see the [JavaScript output](javascript-output.md). An engine that the system ends before it can answer (the kernel kills a process that asks too much) gives no stop: the limits above are there so that it does not happen in the interpreter.

A program that ends normally exits with the status 0.

### 3.4 Failures

A **failure** is one more way a block ends, beside `return`, `break` and `continue`. A `throw`, or a call of a function that fails, fails at the place where it stands, with its error.

**A failure goes to the innermost handler, else it leaves the function.** The innermost `do … catch` whose first block holds the statement, at any depth of blocks, receives it: its local `error` receives the error and its handler runs. A statement inside the handler, or inside the first block of an inner `do`, belongs to another one. Without such a statement the error leaves the function, and the call fails in its caller in turn. A call carries no mark: the callee says whether it can fail.

**A `do … catch` is a branch.** The statement completes when either block completes. `return`, `break` and `continue` cross it as they cross an `if`. A failure in the handler is a failure of the place where the statement stands: the handler does not catch its own errors and does not choose among them. To handle a part of them, it tests the error and throws the rest again. `error` is declared by the statement and lives in the handler only. What the first block changed before it failed stays changed.

**A failure is not a stop.** A stop, a limit of the engine and an internal error end the program; no handler catches them, whatever the type of its error.

**An error that leaves the entry ends the program.** What was written stays. The standard error receives `error: ` followed by the text that `to_text` gives the error, and the status is 1.

```
error: { path = "a.txt", code = 2 }
```

The interpreter verifies the error as any store: when it enters the `error` of a handler and when it leaves a function, by its `throws` type. A broken proof is an internal error (status 70), which no handler catches either.

### 3.5 Tasks

A **task** runs one call beside the others. All tasks share one thread and take turns: a task keeps the thread until it waits or ends. The entry, or a test, is the **root** task.

**`start f(a, b)` creates a task.** The arguments are read, copied, moved or lent at once, by the contract of the parameters. A scalar given to a read-only parameter is copied: a number, a Boolean, a string, an enumeration or a union of these, [whatever the type of the parameter](../conformance/ir/level-5/start-converts-scalars.ir). Any other [lent place](../conformance/ir/level-5/loans.ir) stays lent until the task ends. The body runs from the first turn of the task. `f` is any function, async or not. `finalize g` names the destructor of a result that nobody takes.

**An awaited call is a plain call.** `call f(a)` of an async function runs its body in the same task. It changes no turn unless the body really waits: a [wait for a task that has ended](../conformance/ir/level-5/turns.ir) goes on at once. Each wait of the callee is a wait of all its callers.

#### Turns

Every engine gives the turns in the same order, so a program without a clock prints the same text everywhere.

1. A new task, and a task whose wait has ended, go to the end of the **ready** queue.
2. A task that yields goes to the end of the **yielded** queue.
3. A sleep ends at the time of its call plus its duration. Before each turn, the tasks whose sleep has ended become ready, by end time then by order of the calls.
4. The next turn goes to the first ready task. It goes to the first yielded task when none is ready, or once 16 ready turns in a row [have passed while a task stood in the yielded queue](../conformance/ir/level-5/yielded-share.ir).
5. When no task is ready or yielded, the thread sleeps until the first end time. A task can only wait for a task that it owns. It can take its own handle [from a module value](../packages/interpreter/tests/programs/a-task-that-waits-for-itself-is-left.ir): it then never ends, and no engine destroys what it holds. When all of them wait and [none can wake a ticket](../conformance/ir/level-6/park.ir), nothing can go on: `stop: every task waits, and nothing can wake one`, with the status 101.

The end of a task makes the task that waits for it ready. A task keeps the way it ended, and its rank among the ends, after its outcome is taken or cancelled. A handle has one owner, so there is one such task at most. `task.first` and `task.first_failed` wait once for the whole array, and only the end that decides their answer makes them ready.

`task.turn` yields when the current turn has lasted more than 4 milliseconds. The interpreter has no clock: its time advances by a microsecond at each `task.turn`, and jumps to the end of the first sleep when no task can run.

#### Cancellation

`task.cancel(t)` ends a task without an outcome. What it does depends on where the task stands.

| State | Effect |
| --- | --- |
| Ended, its outcome not taken | Destroys the result at once with the destructor of its `start`. The task becomes cancelled. |
| Cancelled, or its outcome taken | None |
| Before its first turn | Its body never runs. The [arguments it owns](../conformance/ir/level-5/cancel-before-first-turn.ir) are destroyed by the registrations that open the body of its function: each `defer_drop` of a parameter, before any other statement. |
| Waits | Leaves its calls from the innermost one, as a `return` leaves a block: the [registered drops](../conformance/ir/level-5/cancel-waiting.ir) run and no handler does. |
| Runs, or started a task that runs | The cancellation waits for the end of the turn. The task goes on [to its next wait](../conformance/ir/level-5/cancel-running.ir) or to its end, then is left in the same way. |

The last row looks at who started whom, through tasks that have ended too, because a task can read what its starter lent. It also covers a task whose drops are running. A detached task lends nothing from its starter, which does not count. The cancellations that wait are carried out at the end of the turn, in the order of the calls.

`task.cancel` returns once the drops have run, except in the last row. It makes the task that waits for `t` ready. The destructor of a task type cancels it, so the drop of a handle, on any exit, ends the task.

#### Blocking calls

`block f(a)` runs the call to its end without giving the thread to another task. Until it returns or fails, in every function it calls:

- `start` runs the new task to its end at once.
- `task.yield` and `task.turn` do nothing, and `time.sleep` keeps the thread.
- A wait for a task that has not ended, or `task.park`, can never end: `stop: a blocking call waits for a task that cannot run`, on one line with the status 101. The task of an [action](#actions-of-a-worker) is the exception: the actions of its worker run until this one ends.

`block time.sleep(ms)` keeps the thread for this time only, and `block task.wait(t)` until the end of an action.

The end of a blocking call, of a task that it starts or of a wait inside it is not the end of a turn.

#### Actions of a worker

`act f(copy(w), a)` gives a call to a [worker](threads.md#workers), its first argument. The function owns each parameter, or the parameter is a scalar. As a value, it gives a `Task` with the outcome of `f`. An engine can run `f` on another thread.

- **The actions of a worker run in the order of their `act`.** The first turn of one comes after the end of the one before it, whatever this one waits for.
- **`task.cancel` before the first turn** removes the action and drops its arguments, as for a task that never ran. Afterwards, the task becomes cancelled at once. The action goes on, and its outcome is dropped with its destructor.
- **The [drain](#the-end-of-a-program) of the entry** waits for every action.

**A worker shows** the fields of its contents that are `state`, have no `#`, and hold a scalar without places, an enumeration or a union of these. `worker.read` gives their values at the end of the last action, or those of the `record` before the first one. The end of an action makes the observers of the fields that differ out of date, even when the action fails, and before the task of its caller is ready. An engine with several threads can skip values between two reads, but never gives an older one after a newer one.

#### The end of a program

A **detached** task has no handle: `start f(a)` as a statement. `defer_drain()` opens the body of an entry that detaches tasks or has a [`watch` block](#36-reactivity). At each exit of its outer block, it runs the pending blocks. In an async entry, it then waits for all the detached tasks, including those they start meanwhile. The entry gets its turn when the last one has ended. It then [counts again](../conformance/ir/level-5/drain-again.ir), because another task can have started one before this turn, and waits again if there is one. The lowering repeats it after each registration of the outer block, so no module value is destroyed while a detached task can read it. The first drain that ends makes `task.is_closing` true.

Each run of an entry or of a test has its own queues and its own count of detached tasks. A task that still has a handle at the end is cancelled by the drop of this handle.

The interpreter verifies the promises of the checker here too. A second `task.result`, one on a cancelled task or one before the end is an internal error (status 70).

### 3.6 Reactivity

A **source** knows who depends on a place. An **observer** is code to run again: that of a derived value or of a `watch` block. A program writes every read and every change of an observed place, beside the instruction that reads or writes the storage. A place without a source costs nothing.

#### Sources

The steps of a path lead from a source to that of a part of its place.

| Step | Part |
| --- | --- |
| `"name"` | A field |
| `length` | The number of items of a collection |
| `items` | All the items of a collection, without their number |
| `item(i)`, after `items` | An item: the position is an integer in an array, the key an integer or a string in a table |
| `present`, after an item or a value with parts | Whether the item is there, or which kind of value it is, and not what it holds |

The entry of a map is a pair, so its value is the field `"1"` of the item.

`source(path)` gives a handle on a part, so that a function reads and changes a place of its caller through a parameter of type `Source` or `Source?`. The end of a handle changes nothing. A source exists as long as a handle or an observer needs it. See [handles on one source](../conformance/ir/level-6/shared-handles.ir).

`source_among(%a, %b)` stands for a part of one of the places, when nothing says [which part of which one](../conformance/ir/level-6/sources-among.ir). A part of it is this source itself. To read it is to read each of the places whole, and a change of it is a change of each of them. A place that holds `none` does not count. When none counts, the result is a new source.

**`read(path)` makes the observer that runs depend on the part**, and does nothing when none runs. **`change(path)` puts out of date each observer whose last run read the part, something that contains it or something in it.** It runs no code, so it can stand before or after the write that it tells, as long as no other task runs in between. Both do nothing on a place that holds `none`.

#### Observers

`observer()` declares an observer, and the declarations order them. Its code is a function without parameters that cannot wait.

**A derived value** is a local for the value and an observer. `observer.derive` gives it the code, which computes the value, stores it and returns whether it changed. The code runs at the first `observer.refresh`, then at a refresh that comes after a change of what its last run read. A refresh first brings up to date the derived values that the last run read, in the order of the reads, and stops at the first one that changed. When none has, the code does not run.

**A `watch` block** runs in `observer.watch`, then each time it is [pending](#when-pending-blocks-run). Its code returns its **cleanup function** or `none`. What a run leaves ends before the next run and at the end of the observer:

1. The cleanup function runs, then is dropped.
2. The detached tasks that the run started are cancelled, in the order of their `start`. They are those of the block and of what it calls, and not those of its cleanup function.

**The code that runs reads for one observer**, through every call. A refresh or an `observer.watch` inside it reads for the inner observer until it ends. The cleanup function, the destructors that a cancellation runs and the turn of another task read for nobody.

**A run never puts its own observer out of date.** The [lowering](lowering.md#blocks-that-change-what-they-read) refuses a block that changes what it reads (`REA003`), where it can see the change. Most of the others are changes of a value that exists only during the run, which a new run would create again. The cleanup function of an observer declared during a run belongs to this run: what it changes does not put the observer of the run out of date. [The next change does](../conformance/ir/level-6/changes-what-it-reads.ir), also when a derived value between the two is out of date already.

`observer.end` ends an observer, once:

- A pending block does not run any more, and what its last run left ends.
- An observer that read a derived value depends on what this value read, from then on.
- Its code is dropped, with what it captured. The code of an observer that ends during its own run goes on to its end first.

#### When pending blocks run

A `watch` block out of date, or that read a derived value which may be, is **pending**. The pending blocks run at the end of each turn, when the task waits, ends or fails, and before any other task gets a turn. An awaited call that returns, a wait for a task that has ended and a [blocking call](#blocking-calls) are not such a point.

The next block to run is the first pending one declared after the last one that ran, then the first of all, which starts a new round. A block whose derived values have not changed is brought up to date without a run. A round that would be the 101st in a row stops the program: `stop: the watch blocks keep running each other`, on one line with the status 101.

The end of a turn runs the pending blocks, carries out one of the [cancellations that wait](#cancellation), and repeats both until nothing is left.

A block runs in no turn. While its code or its cleanup function runs, the task that declared it counts as a task that runs: it is the starter of their tasks, and its [cancellation](#cancellation) waits for the end of the turn.

The interpreter verifies the promises of the checker here too. A second `observer.watch` or `observer.derive`, an `observer.refresh` without a derived value and any operation after `observer.end` are internal errors (status 70). An observer that has code and loses its handle before its end is one too, which the interpreter reports where the pending blocks run.

## 4. Validity

The validator checks a program before any engine reads it. It reports every broken rule with the function and the rule. Functions are checked on every core, and the rules come in the order of the functions. The lowering must never produce an invalid program, so a failure of the validator is a bug of the compiler, not an error of the user.

| Rule | A valid program… |
| --- | --- |
| `UniqueFunctionNames` | gives a different name to each function. |
| `EntryExists` | names an existing entry without parameters returning `Void`, `Int53` or `NativeInteger`. Each test names an existing parameterless function returning `Void`. Any entry may fail. |
| `UniqueLocalNames` | gives a different name to each local of a function. |
| `NoVoidLocal` | gives no local the type `Void` or `Never`, so no operand has them either. |
| `ValidNames` | gives each function and each local a name of the [text form](#27-text-form) that is not a reserved word. |
| `ValidRange` | gives each integer type ordered bounds within −2^63 through 2^63 − 1 for ordinary storage or −2^127 through 2^128 − 1 for wide storage. |
| `ValidFields` | gives a Fields type up to 128 distinct paths of source identifiers. Every group occupies one consecutive run of bits and no leaf is a group. |
| `ValidEnumeration` | gives an enumeration at least one member, distinct source identifiers and distinct integer values from 0 through 2^63 − 1. |
| `ValidUnion` | gives a union at least two alternatives with values, each a single kind in strictly increasing [kind order](#23-types). This rejects nested unions in memory, repeated tags even with different data, repeated kinds (including `T??` and `None?`), `Void` and `Never`. |
| `ValidTag` | uses a root member such as `.IndexError` or a qualified tag, with an optional generated declaration number on a qualified tag. Any data type must have values. |
| `ValidLayout` | gives each entry of the [layout table](#recursive-types) a value of finite size, and names only entries of the table. |
| `ValidRecord` | gives each field a type with values, and names the fields of a record by distinct identifiers with an optional `#` prefix, or by exactly the positions `0` to `n − 1` with `n >= 2` (a tuple). No field holds a source, nor does an item (`ValidArray`) or the data of a member (`ValidTag`). The same rules apply inside each field type. |
| `ValidArray` | gives an array or table an item type with values, and a columnar a record. A map entry must be a two-item tuple. Set items and map keys must support equality. |
| `ValidFunction` | gives each function type valid parameter and error types with values and a valid result type. An entry can expose a module value once at its outer level, before any reachable read. |
| `ValidPath` | Each step selects a field, tuple item, collection alternative or item, byte or member data. A write through a table preserves its keys. A shared field has the same type in all listed record payloads. An index is a local or a constant. The validator trusts the bound proof. An assignment never ends at member data. |
| `ReadOnlyParameterFields` | never assigns below a borrowing parameter or changes its collection, including through a local alias. A `mut` or `own` parameter can be changed. |
| `Ownership` | gives each declaration its matching [mode](#ownership-modes) and each call its promised transfers. Only an owned, unexposed local or a `mut` parameter, its fields or its items can move, and the parameter is whole at each exit and at each wait. A closure can borrow a local [that lost a field](../conformance/ir/level-3/capture-after-move.ir): the validator trusts that its code does not read it. Only a whole one can be dropped, and it has at most one registration. A reference keeps its owner and projection, a selection belongs to its declared owner and a view is never written. A view step, or a reference to it, is never replaced and never receives an array call, `array.sort`, `array.swap` and `array.reverse` included. The validator trusts a callee that receives one. A finalized local is replaced by the next statement. A `static` local receives a closure without captures, and nothing assigns, moves or drops it. Each destructor matches the value it consumes. |
| `DeclaredInOrder` | declares each local that is not a parameter exactly once, in the order of the locals of the function, and declares no parameter. |
| `UsedInScope` | reads and assigns a local, its fields or items only after its declaration, inside the block that declares it. The `error` of a `do … catch` is declared at the start of its handler. |
| `AssignedBeforeRead` | reads a local only when it holds a value on every incoming path. A move or drop consumes a binding and any references into it. A field moved on one path is missing after the paths meet, and its siblings stay readable. A handler retains only entry assignments still live at every failure. Loop entries include back edges and `continue` paths until no further assignment is lost. |
| `OperandTypes` | gives `assertion_failed` one or two operands. It gives each operation operands of the types its row of [values](#25-values) allows. Integers and floats never mix, nor do `Float32` and `Float64`. A float constant beside a `Float32` place, or alone in an operation whose destination is a `Float32`, is a `Float32` when it is a binary32 value. The type in `is` must be an exact alternative of the union operand. Equality checks every shared kind. For record equality one type must accept the other under the [equality rule](#25-values). Two unrelated objects or tuples of different lengths fail this rule. Array indices and slice bounds require integers. `slice` and `length` accept a plain array, byte sequence or string. `length` also accepts a table or a pool, and `bound` and `walk` follow it. A path starts at a place of type `Source` or `Source?`, and an `item` is an integer or a string. `key_index` requires a table and a compatible key. `is_live`, `slot_of` and `departures` require a pool, and `slot_of` a place. `unit_at`, `code_unit_at` and `code_point_at` require a plain string and an integer. The validator trusts the bound of the index. Arrays and records admit `to_text` and compare by the same field rule. Arithmetic and ordering refuse arrays, tables, functions, records, tagged values and enumerations. Enumeration equality requires the same enumeration or an integer. |
| `ResultType` | checks each store by the [rule of types](#23-types). A `slice` stores like a use of its array, byte sequence or string. A `record` requires one record shape and one argument per field, checked as for a call. An `array` requires a single array or table alternative and checks each argument against its item type. An exposed local must have the exact type of its module value. A `tag` requires a destination alternative with the given tag and exactly its data operands. A float operation (arithmetic, `negate`, `to_float`, the float functions but the two tests) requires a destination whose number alternative is its float type, never a wider one, because the engines round where the destination says. Integer arithmetic requires a plain integer destination whose bounds govern [overflow](#25-values), except that `or none` requires an optional integer destination. |
| `OverflowOnArithmeticOnly` | writes `or stop`, `or wrap`, `or saturate`, `or none` or `or round` only on the integer arithmetic operations of [section 2.5](#25-values). |
| `BooleanCondition` | tests a Boolean in each `if`, never a union. |
| `KnownCallee` | names existing functions for direct calls, closures and module bindings. An indirect call requires a local of plain function type. |
| `CallArguments` | gives each call the number and the types of arguments its callee takes. A closure supplies a prefix of the target parameters. An indirect call supplies the remaining arguments. Both console calls accept every type with values. An array call requires a place with an array alternative, a plain integer for each index and an item that fits as in `array`. A growing array accepts `array.push` and `array.append` alone. A pool accepts `array.append`, `array.delete`, `array.take` and `pool.add`, which no other array accepts. The source of an append is another place than its receiver. A table call requires a table place and either a compatible item for `put` or an integer index for `take`. An observer call requires the place of an observer, and `watch` and `derive` a moved function of their exact type. A function argument follows the [rule of types](#23-types), including an object with more fields. A borrowed one keeps the storage of its arrays. A constant must be inside its range or belong to its enumeration. |
| `CallResult` | uses a call as a value when its callee returns a value, and as a statement when it returns `Void` or `Never`. |
| `UniqueLabels` | gives a different label to each loop of a function. |
| `LabelInScope` | targets with `break` and `continue` a loop that encloses them. |
| `BoundedNesting` | nests at most 512 blocks inside one another, the body of the function not counted. |
| `NothingAfterExit` | writes no statement after one that never completes: a `return`, a `stop`, a `break`, a `continue`, a `throw`, a call of a function that returns `Never`, a loop without `break`, an `if` or a `do … catch` whose two blocks never complete. A local that every other path assigns counts as assigned after such an `if`. |
| `ReturnValue` | returns a value that the [rule of types](#23-types) accepts for the result type (an object may have extra fields, a constant must be inside its range or belong to its enumeration), no value from a function that returns `Void`, and never returns from a function that returns `Never`. |
| `AlwaysReturns` | ends every path of a function that returns a value with a `return`, a `stop` or a `throw`, and never reaches the end of a function that returns `Never`. |
| `ErrorTypes` | gives an error type with values (never `Void` nor `Never`), and sends the error of each `throw` and of each call of a function that has an error type where the [rule of types](#23-types) accepts it: into the `error` of the innermost `do … catch` whose first block holds the statement, else into the error type of the function. A function without an error type holds no failure that leaves it. |
| `ValidParallel` | gives a parallel loop a counter, an end and a number of threads that are ordinary integers of the target. Its body has no `return`, no jump outside, no wait and no start of a task. |
| `ValidWait` | makes a call that can wait in an async function only, unless it is a `block`. A `block` names an async callee, `time.sleep` or `task.wait`. `defer_drain` stands in the outer block of an entry or test. |

## 5. The crate

[`fa-ir`](../packages/ir/Cargo.toml) depends on `ethnum` and `num-bigint`. It has no dependency on the parser, checker or lowering.

| Item | Role |
| --- | --- |
| `Program` and the types of `program.rs` | The data. A `FunctionId` and a `LocalId` are positions in the table of their program or function, never names. |
| `Display` for `Program` | The text form. It never fails: an identifier outside its table is written `<function 7>` or `<local 7>`, which does not parse. |
| `parse(text)` | Reads the text form. It stops at the first error and gives its line and its column. |
| `validate_for_evaluation(&program)` | Checks a parameterless entry returning a value for compile-time evaluation. |
| `validate(&program)` | Checks the [rules of validity](#4-validity) and gives every broken rule. It never panics, whatever the program. |
| `validate_after(&program, previous, evaluating)` | The same, without the functions that the program [shares with an earlier valid one](incremental-compilation.md#what-a-session-keeps). |

**[Module validation](../packages/ir/src/validation/modules.rs)** starts with an empty set of exposed bindings for each entry. As the entry exposes locals the set grows. The validator follows direct calls and closure targets at their first possible use. Even a closure created before a binding is exposed must be safe to run at creation time. Nothing [calls an entry](../packages/ir/tests/invalid/ValidFunction/called-entry-exposes.ir) that exposes module values, so each one has a single owner.

**The parser resolves the names.** A use above the declaration in the text is accepted by the parser and reported by the validator (`UsedInScope`). A name absent from the function’s declarations, a callee that no function of the text has and an entry that names no function are errors of the parser.

Each parameter, `local`, `borrow` and handler binding makes one local, in the order of the text. When two locals have the same name, the name designates the first, and the validator reports `UniqueLocalNames`. Functions follow the same rule with `UniqueFunctionNames`. An unknown field, tag or index local is a parse error. An integer index on a scalar parses for `ValidPath` to reject. The validator checks field positions even for programs built directly in memory.

**Some broken rules cannot be written in the text form**: an identifier outside its table, a local declared twice, never or out of order, a name the text form cannot write. The validator reports an identifier of a local outside its table under `UsedInScope`, one of a function under `KnownCallee`, the entry under `EntryExists`, and a number of parameters above the number of locals under `DeclaredInOrder`. The tests of these cases change a parsed program.

**A valid program has one text, and one program for its text.** The order of the locals and the syntax of the names are rules of validity for this reason: printing a valid program then parsing the text always gives the same program. The text numbers the keys of the layouts and of the tags from zero, so [the tests](../packages/driver/tests/conformance.rs) print the parsed program again and compare the two texts.

The [crate](../packages/ir/src/lib.rs) uses `ethnum::I256` for constants and bounds of fixed integer types. The signed workspace accommodates negative bounds and the full `UInt128` range. The interpreter uses checked operations and modular arithmetic where a product or power could exceed that workspace. Arbitrary precision values use `num_bigint::BigInt`.

## 6. What the later levels add

The IR grows by addition. These four properties of level 0 never change, because everything below relies on them.

- A call is a statement or the whole right side of one, so a failure, a suspension or a destruction can be attached to it.
- Every value has a named, typed local.
- A block is a scope, and a declaration belongs to a block.
- Every jump names its target.

| Level | Addition |
| --- | --- |
| 4 | [Independent native units](incremental-compilation.md#what-crosses-a-module-boundary) identify imported and exported declarations by stable symbols. Each unit carries the signatures and layouts its calls require. |

## 7. Decisions

Decided by Fable on 2026-12-20, from the [audit of the previous implementation](compiler-architecture.md#why-a-rebuild).

- **One operation per statement, no expression trees.** The interpreter, the validator and the ownership analysis stay small, and the order of evaluation is the order of the lines. The JavaScript generator folds a temporary used once back into its use, which is a choice of presentation: it changes the text, never the order.
- **Only the primitive loop.** `while` and `for` are a `loop` with a `break`. The JavaScript generator recognizes the shape to write a `while`. One more statement kind would have to be understood by every engine and every analysis.
- **A parallel loop is a mark on a loop.** An engine with one thread reads the loop and ignores the mark. The analyses of the body need nothing new either.
- **A limit of the engine stops without a place.** `stop: stack overflow` and `stop: out of memory` are one line each. The place where a stack or a memory runs out depends on the limit of the engine, and JavaScript could only know it by counting every call, which the output must not pay. The text `stack overflow` is the one of the previous implementation (its decision D-26), which the conformance program already expects.
- **Integer types are ranges.** The language defines them so, and it lets one check serve every width. An engine chooses the storage from the range: a number or a `BigInt` in JavaScript, a machine width natively.
- **The IR is lowered for a target.** The bounds of `Integer` differ between JavaScript and native code, and the documentation checks a program per target. The interpreter follows the IR it is given, so it stops where the target would.
- **`console.log` takes several arguments.** It maps to the same call in JavaScript. Without arguments it writes an empty line, like JavaScript; the documentation does not say it.
- **The stop message carries the type name of the source**, because the documentation shows it (`doesn't fit in UInt8`) and the IR type only knows the range.

Decided by Fable on 2026-12-20:

- **A proven integer goes to a narrower type without an operation.** A `narrow` operation would be written by the lowering from the same types the validator reads, so it would prove nothing. The check that matters is the interpreter's, at each store, argument and result. A constant stays strict, because its value is known.
- **A contract leaves nothing in the IR.** The `where` and `ensures` clauses of the [contracts](../documentation/functions/contracts.md) are proved by the [checker](checker.md#6-facts-and-contracts) and erased, and a `predicate` is lowered as a function like another. No instruction, no argument and no saved value exists for a clause, so no engine learns what a contract is. What a proof changes is what the IR already says: an operation without `or stop`, a division without a check, and an index without a check.
- **An operation without a check is a promise, and the interpreter verifies every promise.** The checker proves, the validator and the other engines trust, and the interpreter checks each value where a promise could be broken: an integer or an optional that enters a local, a parameter or a result, a divisor or an exponent, and a plain index. A broken promise is an internal error (status 70), so a wrong proof of the checker fails the conformance programs on the reference engine before it can corrupt a native one. This is the independent check that the [contracts proposal](contracts.md#integration-and-acceptance) asks for, without a second reader of the clauses.
- **`Never` is a result type, beside `Void`**: `function %fail(): Never {`. A call of such a function is a statement and ends its path, as `return` and `stop` do. The body of such a function never reaches its end and holds no `return`, and no local has the type. The validator checks it all from the shape of the body, without any proof of the checker, so the interpreter has no promise to verify. The JavaScript needs nothing new: the function is an ordinary function, and nothing follows its calls.
- **The first version of `assert` used an ordinary `stop`.** Level 1 [tests](../documentation/architecture/testing.md#assertions) require the expression and operand values, and a failed assertion allows the next test to run. The dedicated `assertion_failed` statement carries these values and distinguishes the two exits.

### Tasks

Lead, 2026-12-27.

- **One version of an async function.** A blocking call is a mode of the thread, not a second body. A plain function that starts a task behaves correctly under a blocking call without a third version, and a function value keeps one entry. A second body per function would only save the cost of calls that nearly never wait.
- **The handle stays in its place.** Waiting, taking the result and cancelling go through a place, so the ordinary drop of the handle covers every exit: a failure, a `return` and the cancellation of the task that waits.
- **Cancellation is the end of scopes.** A cancelled task leaves its blocks as a `return` does. No engine has a second list of what to destroy.
- **The turns are part of the meaning.** Three schedulers with a free choice would print three orders, and no test could compare them.
- **The combinators are functions of the IR.** `task.first` and `task.first_failed` are the only waits for several tasks. `Task.all`, `Task.any` and `Task.settled` are written with them once, for every engine.
- **The interpreter resumes a task from its position.** A wait leaves the blocks and the calls without ending them, and each one notes the statement where it stands. The next turn runs the same code down to the wait again, so its cost grows with the depth of the awaited calls. A cancelled task goes down the same way, then its wait gives a flow that no handler receives.
- **A borrower reads and writes the storage of the owner** in the interpreter: a lent place, a capture and a module value are a reference to the locals that hold them. The tasks see each change at once, and a loan outlives the call that relayed it.

### Reactivity

Lead, 2026-12-28.

- **The engines know sources, not reactive places.** The [reactivity pass](lowering.md#reactivity-pass) writes every read and every change as a statement, once for the three engines. An engine that guessed them from the storage would need the whole analysis, and three of them would disagree.
- **A handle is a value.** A function that receives an observed place takes its source as one more argument, so a function has one version and the call of a function value follows its type.
- **An unknown part has a source too.** The function that receives it reads and changes it as any other one, and no call needs to know what its function does with it. Only the runtime knows that several places wake.
- **The length and the items are two parts.** A loop over a list depends on both, a counter on the length only and a lookup on one item only. The `bound` of an index test says that the code depends on the item that it looks for, not on the length.
- **A change marks, a read computes.** Between the two, any number of changes costs one run, and the order of the declarations gives the order of the runs in every engine.
- **The interpreter and the native runtime share the [graph](../packages/operations/src/observers.rs).** It never runs the code of an observer: it says which one must run next. A long chain of derived values uses no stack, and a runtime never calls a program while it holds its own state.
- **A source stands beside its place, never in a value.** Being reactive is a property of a place. A source in each object would need a walk for each copy, each comparison and each replacement of an object that holds others, and each engine would do it.
- **The tasks of a run are found when they start.** A function that a block calls can start a task, and its author does not know that a block calls it.

### Binary64

Decided by Fable on 2026-12-20.

- **One float type for now.** `Float64` has the same precision on every target.
- **Constants compare by bits.** One NaN and two zeros make the text form round-trip exactly.
- **Operand types select arithmetic.** Only `divide` and `to_float` need new operations. The existing arithmetic, comparison and text operations follow [the table](#25-values), `floor_divide`, `floor_remainder` and `power` included: on floats they take no `or stop` and their right operand has no condition.
- **Float floor division follows the integers.** The quotient comes from the remainder by [one sequence of binary64 operations](#25-values) that every engine runs, so all give the same bits.
- **Power comes from the platform.** It follows ECMAScript, and the rounding of an inexact power may differ between engines, as for every elementary function.
- **One printed form.** The console and `to_text` use the decimal that JavaScript gives.
- **A JavaScript float is a number.** Its sign of zero survives every operation according to IEEE 754. See [JavaScript output](javascript-output.md#floats).
- **The interpreter keeps integers exact.** A separate float value leaves the integer checks and their promises intact.
- **Control flow stays the same.** Parameters, results, locals, branches, loops and calls carry floats by the existing rules.

### Float32

Decided by Fable on 2026-12-20.

- **`Float32` is a type of the IR** whose values are the binary32 values. Its kind is the number, so a union holds one of an integer type, `Float64` and `Float32`.
- **One rule for every operation.** A `Float32` operation is the `Float64` operation on the same values, rounded to the nearest binary32 value. The interpreter computes with its `Float64` functions and rounds (`as f32`), JavaScript writes `Math.fround(…)` around the expression of `Float64`. No second set of float functions.
- **The destination says where to round.** A float operation stores into its own float type, never into a wider one, so each engine reads the rounding from the destination, as an integer operation reads its range there. `to_float` gives the float type of its destination from an integer or a float. The lowering stores into a temporary of the operation's type when the place is wider.
- **Operands never mix.** Arithmetic, orders and equality take two `Float32` or two `Float64`. A float constant has no type of its own: it is a `Float32` beside a `Float32` place, or alone in an operation whose destination is a `Float32`, when it is a binary32 value, as an integer constant is a value of any range that holds it.
- **Stores widen.** A `Float32` goes into a `Float64` place as it is. A constant in a `Float32` place is a binary32 value exactly, and the text writes it with the digits of its `Float64` (`0.10000000149011612`).
- **The interpreter keeps one float value.** A `Float32` is the `f64` it is, with a mark of the type of the last place it entered, set and cleared by the store as the member of an enumeration is. The mark chooses the printed form. The store verifies that a value entering a `Float32` place is a binary32 value.
- **One printed form, two writers.** The [shortest rounding](#25-values) that reads back, ties away from zero: `$float32Text` in JavaScript, a loop on the exact digits of the value (`{:.112e}`, which writes every digit of a binary32 value) in the interpreter.

### Optionals

Decided by Fable on 2026-12-20.

`None` has the sole value `none`. The spelling `T?` is the [union](#unions) of `T` and `None`. The lowering keeps `equal(x, none)` for a comparison with the constant.

### Records

Decided by Fable on 2026-12-20.

- **A record type belongs to the type tree.** `Type::Record` holds named fields in order. It needs no name or table of its own. Acceptance and the interpreter's checks descend through the fields, including ranges and optionals.
- **One constructor.** `record` takes the fields in destination order. Each argument is an operand, so the order of evaluation remains the order of statements.
- **Field origins for configuration evaluation.** In `record(default("build"), spread(base.minify), true)`, the first field comes from a built-in configuration default, the second copies its origin from a field place and the third is explicit. These markers annotate operands without adding operations. The interpreter preserves omissions when copying or projecting a record and clears them along a written path. Only [inspection of the exported value](../packages/interpreter/src/evaluation.rs) skips omitted fields. Fa reads, equality, printing and JavaScript generation use the initialized values.
- **One place for reads and assignments.** `Operand::Place` and `Statement::Assign` use a local and a path of field positions. An empty path selects the local itself. Only a record admits a field step, optional or not. The place supplies the destination type, including the bounds for `or stop`.
- **Ordinary records have value semantics.** The interpreter shares storage with `Rc` and uses `Rc::make_mut` along the written path. It counts the field slots of each allocation once. JavaScript [copies at the stores](javascript-output.md#record-copies) where a change could be seen, and [shares](javascript-output.md#record-sharing) elsewhere.
- **A path can cross a union.** A copy before each step would give a read a second name and an assignment a copy in and a copy back.
- **Parameters borrow by default.** An `own` parameter permits writes to its value, and a `mut` parameter writes the storage of its argument. Rebinding a borrowed parameter itself changes only that local.

### Record equality and printing

Decided by Fable on 2026-12-20.

- **Equality follows the fields.** The validator uses the same traversal of names and types as a store. At each field it applies the equality rule, which also lets any value compare with `none`.
- **One printed form for `to_text` and both consoles.** Records use Fa notation. Only strings inside records take quotes and the six [escapes](#25-values). The IR text form additionally escapes other control characters.
- **The interpreter compares and prints records using the retained fields.** The console streams the text. For `to_text` the interpreter counts the bytes before allocating, since several fields can share one large string.

### Tuples

Decided by Fable on 2026-12-20.

- **A tuple is a record whose fields are named by their positions**, `0`, `1`, … in order. A field of an object is named by an identifier of the source, which never starts with a digit, so the names say which of the two a record is, and no new type nor flag is needed. `ValidRecord` refuses positions out of order, positions that start at `1`, positions mixed with identifiers, and a tuple of one item: the language has no empty tuple and no tuple of one item. `fa_ir::is_tuple` tells a tuple from an object, and every writer asks it.
- **Everything else of records applies as it is.** A tuple is not an object, since the names differ, and two tuples agree item by item. `record(a, b)` takes its shape from the destination. Places, paths through an optional tuple, the promises the interpreter verifies, the memory it counts, the copies and the sharing rule of JavaScript, equality item by item, a tuple inside an object and an object inside a tuple: none has a line of its own.
- **Only the written forms differ**, each where the form of a record is written: the type `(Int53, String)` in the text, a step `pair[0]` (`fa_ir::step`, which the parser reads back and both printers write), the printed value `(1, "one")` in the interpreter and in JavaScript. A dot followed by digits stays the suffix of a local name, so `pair.0` names a local, never an item.

### Structural records

Decided by Fable on 2026-12-20.

- **An object supplies every expected field by name.** The [rule of types](#23-types) applies recursively at every store, argument and result. A tuple keeps its length and its positions. A literal still gives `record` exactly one operand per destination field.
- **The interpreter projects and verifies in one walk.** Equal field lists already have the right positions and verified values, so the record stays shared. Otherwise the interpreter selects the retained values by name in destination order and checks their ranges and presence. A path can keep using positions. The same projection serves as a parameter view while writes through parameters remain forbidden.
- **Equality uses the accepting record for each shared record kind.** The interpreter reads the corresponding fields by name without projecting either operand into a store. The direction cannot change from one field to the next.
- **Printing follows the operand type.** The same narrowed value prints the same fields in the same order in every engine, even when [JavaScript shares a wider object](javascript-output.md#structural-records).

### Unions

Decided by Fable on 2026-12-20.

- **One type tree, one constructor.** A type is a tree, so it prints alone and two types are equal when they are written alike: a table of types with identifiers would make a type print only with its program. The [kind order](#23-types) gives each union a single printed form. Each engine reads the same alternatives, including `None`.
- **The value identifies the alternative.** An interpreter record keeps its field layout. The field names distinguish a tuple from an object. Multiple object alternatives use transparent tags. Projection selects fields by name at a store, while a path selects a position or a shared field.
- **A kind test selects a representation.** The checker supplies any additional comparisons of integer bounds or string literals. Equality compares contents and printing follows the held value.

### Enumerations

Decided by Fable on 2026-12-20.

- **The type holds the names.** `Type::Enumeration` holds ordered pairs of names and integer values. The [text form](#27-text-form) writes either all values or none. Nominal identity and member types belong to the checker.
- **The value is an integer.** Constants and stores in either direction use the [integer rules](#23-types) with a membership check in place of a range check. Equality compares the integers directly. The number kind gives `is`, unions and optionals their usual behavior. Arithmetic and ordering require an integer local first.
- **Only the printed form needs the name.** The interpreter borrows the matching member when it verifies a store and clears it on a store into an integer. This lets both consoles and `to_text` print a name even in a nested record without looking up the operand type again. An absent optional still prints `none`.
- The checker and lowering follow separately. `members`, `toString()`, `parse`, a member as a type and `Fields` are outside this slice.

### Tagged types

Decided by Fable on 2026-12-20.

- **A root member has no qualifier.** It is a built-in error, or the member that has the name of its union. Its leading dot distinguishes it from a local in the text, as in `tag(.IndexError, data)` and `error[.IndexError].index`. The dot stays in the identity of the tag. `tag_label` omits it for display.
- **A member is a type in the tree.** `Type::Tagged` holds the full tag and optional data, written in parentheses. The lowering gives each tag one definition. The validator checks each occurrence locally.
- **A named union uses the existing alternatives.** `Kind::Tagged` carries the tag, so sorting, matching, narrowing, equality and `is` use the ordinary union rules. Combining two named unions flattens both. A single member such as `UserId.User(Int53)` stands alone.
- **The data occupies one field when present.** The constructor selects its layout by tag. The path names that same slot by tag and can assign below it. A tagged value and its data remain distinct at every store.
- **The interpreter retains the layout with the value.** The same storage verifies proofs, projects fields and copies on write. For example, selecting circle data on a point reports `internal error: Shape.Point is outside Shape.Circle({ radius: Float64 }) (function main of main.fa)` and exits with status 70. Equality and the [printed form](#25-values) use the retained tag and data.
- **Transparent tags** preserve identity in equality and kind tests. Printing a literal member or an anonymous object shows only the data in the surrounding text context. An error retains its qualified name.

### Errors

Decided by Fable on 2026-12-20.

- **A function may fail.** After its result type, `throws` and one type with values: the type of the errors that leave the function. A function that cannot fail writes nothing. The IR asks nothing more of the type: a string, an integer, a record or a union are errors in the tests, and that an error is a member of an `Errors` type is the checker's business.
- **An error is a value like any other.** `throw` takes an operand, a handler stores the error in a local, and the rule of types decides where an error may go, as it decides a store.
- **A failure is one more way a block ends**, beside `return`, `break` and `continue`. `throw` ends its path as `return` does, and the rules on what follows a `return` apply to it. The interpreter carries a failure in the value that carries a `return`.
- **The handler is a block.** `do { … } catch error: Type { … }` is a statement of two blocks, which the validator walks as an `if`: the handler starts from the state before the statement, since the first block may fail before or after any of its statements, and after the statement a local is assigned when both blocks assign it. `error` is declared at the start of the handler and lives in it only.
- **A failure goes to the innermost handler, else it leaves the function.** One rule for `throw` and for a call of a function that fails: its error must go into the `error` of the innermost `do` whose first block holds the statement, or else into the error type of the function. A call carries no mark: `try` is what the checker asks of a call that fails, not a notion of the IR. A handler does not choose among errors: it tests the error and throws the rest again.
- **The entry may fail.** An error that leaves it ends the program with `error: ` and the text of `to_text`, then the status 1. A stop and an internal error are not errors: no handler catches them.
- **The interpreter verifies the error as any store**, at the handler and at the exit of a function. Neither the validator nor JavaScript can see a broken proof there.
- **The source checker** supplies error members, including [prelude errors](checker.md#525-errors), using the ordinary tagged types.

### Arrays

Decided by Fable on 2026-12-20.

- **One item type and one kind shared with tuples.** `Array<T>` accepts arrays by the field rule. A union can contain only one array or tuple. The usual kind test handles `is(value, Array<Int53>)`.
- **The destination supplies the item type.** The same constructor walk feeds every operand to its slot, including zero operands for `array()`. The unary operation `length` gives an integer.
- **Every index is proven.** A place holds positions and indices. The checker supplies signed bounds and failure paths. The interpreter verifies the selected alternative and the normalized position before entering an item.
- **An array is a value.** The interpreter stores and meters item slots like record fields, shares the allocation and copies along a written path. A change of item type projects and verifies each item. Equality compares lengths and ordered contents. Both consoles and `to_text` use the same bracketed form and field quoting.
- **Inline and growing arrays** are arrays with another storage, which holds the initialized items only. The checker supplies the capacity checks. `array.push` and `array.append` are the only array calls that a growing array accepts. The interpreter and JavaScript treat these storages alike.

### Array operations

Decided by Fable on 2026-12-20.

- **An effect is a [call](#26-statements).** `push`, `insert`, `delete`, `take`, `pop`, `reverse` and `sort` change the first argument in place. The interpreter detaches shared storage along the written path and counts each new slot against its memory limit before insertion. Removal releases the slot.
- **An item crosses a store in either direction.** Adding one follows the array constructor rule. A result of `take` or `pop` follows the ordinary call rule, including narrowing on proof. Popping an optional can give `none` from either an empty array or a stored `none`.
- **A slice is a [value](#25-values).** The new array and the source can change independently. All indices and half-open bounds are proven. The lowering normalizes negative indices and ranges and writes tests and throws for unproven bounds.
- **Storage hints** preserve argument evaluation. `clear` assigns `array()`. Dynamic arrays, growing arrays and strings report length as capacity on the active engines. An inline array reports its declared capacity after evaluating the receiver.
- **[Reordering](../conformance/ir/level-1/array-reordering.ir)** preserves length. Natural sort accepts integer ranges (including a union of both storage kinds), `BigInt`, `Float32`, `Float64`, `Percentage` and `String`. It uses ascending numeric or UTF-16 code unit order. Equivalent values retain their relative order, including signed zeros. NaNs form a final equivalent group.
- The checker uses a [private copy](checker.md#524-arrays) for `reverse()` and `sort()`. The loop for `sum()` uses the ordinary addition and overflow operators.

### Strings

Decided by Fable on 2026-12-20.

- **A string is a sequence of UTF-16 code units**, as the [documentation](../documentation/values/strings.md) says: a JavaScript string on every engine. A lone surrogate is a value a string can hold. A constant never holds one, and its rule does not change: a lone surrogate comes from an operation that cuts a pair.
- **The interpreter holds the code units.** It is the reference, not the fast engine: a text is its units (`u16`), so equality and order are those of the units, a concatenation of two halves is the pair again and a length is a count, none with a line of its own. A printed form goes to a printer that takes text and units: a new string keeps them, a writer of UTF-8 replaces each lone surrogate. The meter counts two bytes per code unit, the memory the units take, so the programs of the limits make strings of half as many units as before for the same bytes.
- **`length`** counts array items, bytes or UTF-16 units according to the type of its operand.
- **Three operations read a string at an index**, beside `concatenate`: `unit_at` gives the unit as a string of one unit, `code_unit_at` as a `UInt16`, `code_point_at` the code point that starts there. They are operations and not steps of a place: the item of an array can be assigned, while a unit of a string is a new string, since the language has no character type and no assignment of a unit. `for character in text` will be a loop of the lowering that reads `code_point_at` and adds `length(character)` to its index.
- **The index is proven.** The interpreter verifies it at each operation. The checked program supplies tests and typed failures for uncertain reads and produces `none` on a failed `get`.
- **An output replaces each lone surrogate with U+FFFD**: `console.log`, `console.error` and the `error:` line of an error that leaves the entry. `to_text`, a template and the printed form of a record keep the units as they are. Bun 1.4.5 and Node 26.13.1 write `EF BF BD` for a lone surrogate on both consoles, alone and inside a longer text, so JavaScript needs no helper.
- **Nothing else changes**: the escapes of a quoted string inside a record, the comparison by code units, the constants.
- The checker normalizes string indices and slice endpoints in UTF-16 units. The interpreter verifies both bounds, copies the selected units and accounts for their memory. JavaScript uses `.slice(start, end)`.
- **[Text operations](../conformance/ir/level-1/text-operations.ir)** use `Value::Transform` with a `StringOperation` and its operands. The validator checks arity, argument types and the result type. Splitting on an empty separator gives individual code units. Character segmentation uses extended grapheme clusters. Padding uses a target length in units and can cut a surrogate pair.

### Bytes and UTF-8

[Byte sequence operations](../conformance/ir/level-1/bytes.ir) preserve the fixed length of a value. The [interpreter](../packages/interpreter/src/strings.rs) uses copy-on-write item slots and meters each slot like an array item. Thus its memory limit depends on the slot size as well as the byte count. JavaScript uses `Uint8Array`.

[Encoding and decoding](../conformance/ir/level-1/utf8.ir) preserve an initial byte order mark. Encoding replaces isolated surrogates with U+FFFD. Strict decoding returns a string or the zero-based start of the first invalid subsequence. The checked failure path uses that position to construct `Utf8Error`. Lossy decoding emits one U+FFFD per maximal invalid subpart.
