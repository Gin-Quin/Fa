# Arrays

An array holds an ordered list of values of the same type. Arrays can be mutable or immutable.

A list literal `[...]` is an array, unless the context expects another collection (see [creating collections](#creating-collections)).

```fa
let myArray = [1, 2, 3] -- immutable
let myTypedArray: Array<Integer> = [1, 2, 3]

mutable myMutableArray = [1, 2, 3] -- mutable
mutable myTypedMutableArray: Array<Integer> = [1, 2, 3]
```

Without an expected type, the elements of a literal get their base types, joined like the branches of an `if`. For example, `[1, "a"]` is an `Array<Integer | String>`, and mixing integer and float literals, like `[1, 2.5]`, is an error (write `1.0` or annotate the array as `Array<Float>`).

Give an empty array its type explicitly.

```fa
mutable empty: Array<Integer> = []
```

Reserve capacity up front when you know the size, with the `capacity` option of `from`.

```fa
mutable buffer = Array<Integer>.from([], capacity = 1000)
```

:::note
Every target supports [moves and explicit copies](/advanced/memory-management), references to items and slices, and mutation effects. For objects that keep their place, use a [pool](/collections/pools) or a [columnar](/collections/columnars).
:::

Arrays own their storage. The native design allows immutable values in read-only data or bounded stack storage. See [memory management](/advanced/memory-management).

For a small list with a fixed maximum length, use an [InlineArray](/collections/inline-arrays). Its items stay inside its owner and never move on `push`. For exactly a fixed count of initialized items, use [CArray](/advanced/foreign-code).

## Creating collections

A list literal `[...]` can construct any collection, including `Array`, `Set`, `Map`, `Pool` and `Columnar`. Use braces `{ ... }` for objects. A declaration, parameter, result type or field can give the literal its collection type.

```fa
let numbers: Set<Integer> = [1, 2, 3]
let scores: Map<String, Integer> = [("ana", 12), ("bao", 17)]

function total = (values: Set<Integer>): Integer => values.sum()
console.log(total([1, 2, 3])) -- 6
```

When a union contains an array, a list literal chooses it. For example, `[1, 2]` given to `Array<Integer> | Set<Integer>` constructs an array. Otherwise the literal chooses the only collection in the union, as in `Set<Integer>?`. Multiple choices without an array give `CL026`. Specify the intended collection with `Set.from` or `Map.from`.

Without context, `from` can infer the element type or accept it explicitly.

```fa
let distinctCount = Set.from([1, 2, 2, 3]).size
let floats = Set<Float>.from([1, 2, 3])
console.log(distinctCount, floats.includes(2.0)) -- 3 true
```

A spread `...source` adds the items of another collection at that point. Each expression runs once in source order. Map entries spread as pairs. Sets keep one instance of each distinct item.

```fa
let middle = [2, 2, 3]
let all = [1, ...middle, 4]
let unique: Set<Integer> = [...all]
let [first, ...rest] = all
console.log(first, rest, unique.size) -- 1 [2, 2, 3, 4] 4
```

### Items chosen with `if` and `for`

An `if` without an `else` adds an item or nothing. A `for` adds the value of its body at each round:

```fa
let recentFiles = ["a.txt", "b.txt"]
function menuItems = (canSave: Boolean) => [
	"Open"
	if canSave { "Save" }
	for file in recentFiles { file.toUpperCase() }
	"Quit"
]
console.log(menuItems(false)) -- ["Open", "A.TXT", "B.TXT", "Quit"]
```

The block works as everywhere else: it can hold other statements, and its last expression is its value. An `if` with an `else` adds the value of the chosen branch, as any `if` used as a value.

The last expression of the block of an `if`, a `for` or a `when` is an item in turn. So they nest, and a block can end with a spread to add several items:

```fa
let evens = [
	for number in 1..=4 {
		if number %% 2 == 0 { number * 10 }
	}
]
console.log(evens) -- [20, 40]

function commands = (canSave: Boolean) => [
	"open"
	if canSave { ...["save", "saveAs"] }
]
console.log(commands(true)) -- ["open", "save", "saveAs"]
```

- This holds in every list literal, so it builds a `Set` or a `Map` too: `if signedIn { ("Authorization", token) }` adds an entry.
- The items are added in the order of the source.
- The items give the type of the list as in any other literal, whichever branch adds them.
- `try` and `await` work in these blocks as in the rest of the function.
- `break` and `continue` can't target such a `for` (`E-LOOP-12`): an `if` says which items are added. A `while` and a `loop` add nothing, so they are not items.
- A block that ends without a value is an error, since it adds nothing: `E-DECL-9`, or `E-IF-3` when the other branch gives a value.
- The arguments of a call are not a list: write `console.log(...[for file in files { file.name }])`.

To transform or filter one whole collection, prefer [`map` and `filter`](/control-flow/loops#iterating-with-methods). Use `if` and `for` for a list that mixes fixed, conditional and repeated items. In a [tree of elements](/advanced/components#the-tree), always use `for`, which keeps the instances.

### Capacity of a new collection

The `capacity` option of `from` is a storage hint for resizable collections, including growing collections and `OrderedColumnar`. Sets use [standard hashing and equality](/collections/sets#standard-hashing-and-equality). A separate key belongs in a map. Any other option gives `FN023`.

Using `from` where the context already gives the type, with no option passed, produces a warning. The canonical spelling is a plain list literal. The specification calls for the formatter to make this change automatically.

## Capacity and reservation

A resizable collection has a read-only `capacity: Integer where self >= 0` property and a method `reserve(additional: Integer where self >= 0)` returning `Void`. These apply to `Array`, `Set`, `Map`, `Pool`, `Columnar`, `OrderedColumnar` and their growing variants. A [`String`](/values/strings#capacity-and-reservation) measures native capacity in bytes.

```fa
mutable buffer = Array<Integer>.from([], capacity = 1000)
for index in 0..1000 {
	buffer.push(index)
}
buffer.reserve(500)
console.log(buffer.length, buffer.capacity) -- 1000 1000 on JavaScript
```

`from(source, capacity = n)` requests space for at least `n` items in total and keeps the entire source. `reserve(n)` requests space for `n` **additional** items beyond the current `length` or `size`. It preserves contents and order and never shrinks storage. Both calls evaluate their arguments once.

In the native design, capacity counts the items that fit before further allocation, including live items. Reserving in advance can avoid repeated allocations. The allocator may provide extra space. Map and set capacity accounts for both entry storage and the load limit of the hash index. Deletion can release pages and reduce capacity.

The current compiler ignores the storage hint on every target and reports the active `length` or `size` as capacity. JavaScript will keep this rule. Compile-time evaluation follows the same rule. Reading capacity takes constant time. The portable guarantee is `capacity >= length` or `capacity >= size`. In the example, native storage would hold at least 1500 items. For a portable limit, compare `length` or `size` with a bound of your own.

`reserve` requires a mutable receiver on every target. The [reference rules](/advanced/reference-checking) distinguish two cases.

- `Array`, `Set` and `OrderedColumnar` declare `mutates self`. Reallocation can move every item, so existing references are invalidated even if a particular reservation fits.
- `Map`, `Pool`, `Columnar` and growing collections declare `mutates self.capacity`. References into existing items and into `size` or `length` remain valid.

An effect on `length` or `size` includes `capacity`. For a `GrowingArray`, a function declaring `mutates items.length` may call `items.reserve`. Declaring `mutates items.capacity` alone allows neither `push` nor `add`. A copy preserves values and can have a different capacity. Reserve space on the destination when needed.

## Adding and removing items

```fa
mutable users = ["Ana", "Bao"]

users.push("Cleo")     -- ["Ana", "Bao", "Cleo"]
users.insert(1, "Dan") -- ["Ana", "Dan", "Bao", "Cleo"]
users.delete(0)        -- ["Dan", "Bao", "Cleo"]
console.log(users.take(1)) -- Bao
console.log(users.pop()) -- Cleo
users.clear() -- []
```

`push` takes several items and [spread](#slicing-and-copying) collections, by the rules of a [variadic parameter](/functions/defining-functions#variadic-parameters). It evaluates its arguments from left to right, then adds the items in this order. An argument can't change a collection that an earlier one spreads. A spread list of objects or of resources [moves](/advanced/memory-management#structures) at its last use. To keep a list of objects, write `...copy others`.

```fa
let others = [7, 8]
mutable items = [1, 2]
items.push(...others)
items.push(3, ...others, 4)
console.log(items) -- [1, 2, 7, 8, 3, 7, 8, 4]
```

`insert`, `delete` and `take` use the same [bounds checks](#smart-bound-checks) as indexing. `insert` also accepts `length` to append. `take` removes and returns the indexed item. `pop` removes and returns the last item or gives `none` for an empty array. The compiler knows the length at each step above, so no `try` is needed.

Adding or removing items requires a mutable array. The effects specify which references become invalid. Declare an invalidated reference again with `use` before reading it. See [owned references](/advanced/owned-references#after-invalidation).

- `push` and `insert` can move all items when reallocating. They declare `mutates self`.
- `delete(index)` shifts subsequent items. It declares `invalidates self[index..]`, preserving earlier references.
- `pop` declares `invalidates self[self.length - 1]`, affecting only the removed item.

```fa
mutable users = ["Ana", "Bao", "Cleo"]
use first = users[0]
use last = users[2]

console.log(last) -- Cleo
console.log(users.pop()) -- invalidates `last` only
console.log(first) -- "Ana"

users.push("Dan")

console.log(first) -- error, push invalidated first (REF001)
```

## Access and update

```fa
let numbers = [10, 20, 30]
let first = numbers[0]

mutable scores = [100, 90, 80]
scores[1] = 95
```

Negative indices count from the end. If the compiler cannot prove an index valid, indexing throws `IndexError` on a miss. Propagate it with `try` or handle it with `catch` like any other [error](/values/errors). See [smart bound checks](#smart-bound-checks).

Use `get` to receive an [optional](/values/optionals) value. Test membership with `is in`, `is not in` or `includes`. Array membership uses ordinary equality, so `Float.nan` never matches itself. A [set](/collections/sets#standard-hashing-and-equality) uses key equality.

```fa
let numbers = [10, 20, 30]
console.log(numbers[-1], numbers.get(5) ?? 0) -- 30 0
console.log(20 is in numbers, numbers.includes(25)) -- true false
```

Testing membership in a literal array can narrow the tested value. That proof lasts while the value is unchanged.

```fa
type Role = "admin" | "moderator"
function welcome = (role: Role) => console.log(role)
function check = (name: String) => {
	if name is in ["admin", "moderator"] { welcome(name) }
}
check("admin")
```

`get` gives an optional reference. Bind it with `use` to keep the reference, for example `(Integer in numbers)?`. Binding the result with `let` follows the [ownership rules](#slicing-and-copying) for the item.

## Iteration

```fa
let items = ["a", "b", "c"]

for item in items {
	console.log(item)
}

for item, index in items {
	console.log("{index}: {item}")
}
```

The loop variable refers to the current item. Writing through it updates a mutable array.

```fa
mutable scores = [1, 2, 3]

for score in scores {
	score *= 10
}

console.log(scores) -- [10, 20, 30]
```

Adding or removing items of an array while iterating over it is a compile error. See [loops](/control-flow/loops#loop-variables-and-ownership).

## Slicing and copying

Indexing with a [range](/values/ranges) copies selected items into an independent array. `..` excludes the upper bound and `..=` includes it. A negative endpoint counts from the end.

```fa
let data = [1, 2, 3, 4, 5]
let middle = data[1..4]
let same = data[1..=3]
let tail = data[-2..]
console.log(middle, middle == same, tail) -- [2, 3, 4] true [4, 5]
```

A start equal to `length` gives an empty slice. Reversed normalized bounds also give an empty slice, and `[..]` succeeds on an empty array. Bounds must stay within `-length` and `length`. An inclusive end must designate an existing item. To include every item, write `data[0..data.length]`. The compiler rejects `data[0..=data.length]`. Unproven bounds can throw `IndexError`. The same rules apply to strings and `Bytes`.

The [ownership rules](/advanced/memory-management) move an existing array at its last use. Write `let duplicate = copy original` to keep both. Indexing, `get` and iteration normally borrow items. A sequential `for` can [take each item](/advanced/memory-management#iteration-and-ownership) at the last use of a local array. Storing a borrowed structure requires `copy`. A stored structure must move from a last-use owner or be explicitly copied (`MEM004`). Unique items cannot be duplicated (`MEM003`). Callback parameters are borrowed, so `nested.some((item) => item.length > 0)` copies nothing.

### Construction with structure items

The same ownership rule covers range slices, `filter`, `map`, concatenation with spreads, `Array.from` and other collection conversions, iterator `toArray`, array/object spreads and rest patterns. An in-place operation or a reference avoids creating another owner. The explicit copy of a source supplies independent items that can be transferred into the new construction.

```fa
let matrix = [[1], [2]]
let slice = (copy matrix)[0..1]
let filtered = (copy matrix).filter((row) => row.length > 0)
let mapped = matrix.map((row) => copy row)
let concatenated = [...copy matrix, ...copy matrix]
let converted = Array.from(copy matrix)
let spread = [...copy matrix]
let [first, ...rest] = copy matrix
console.log(matrix, slice, filtered, mapped, concatenated)
console.log(converted, spread, first, rest)
```

The same rule applies to the end of an [iterator](/control-flow/loops#element-by-element-with-values).

```fa
let matrix = [[1], [2]]
let collected = (copy matrix).values().toArray()
let short = matrix.values().map((row) => copy row).find((row) => row.length == 1)
console.log(matrix, collected, short)
```

Without those copies, retaining `matrix` while storing its nested arrays is `MEM004`. `matrix.some((row) => row.length > 0)` still borrows and needs no copy. The same item rule applies to set algebra (`union`, `intersection`, `difference` and the planned `symmetricDifference`), non-in-place `sort`/`reverse`, map keys and values, and constructors building other collection kinds.

`mutable use part = items[0..2]` keeps a view of those items. Write individual items or reseat the view with `reuse part = items[2..4]`. Assigning the whole view, even to another array of equal length, is an error. An ordinary mutable slice copy remains assignable.

A view prohibits structural operations, including `push`, `clear`, `reserve`, insertion, deletion, taking, popping and `deleteWhere`. Change the owner and then `reuse` the view.

## Common methods

`length` is a read-only property. Arrays, growing arrays, ordered columnars and strings have positions from `0` to `length - 1`. Sets, maps, pools and columnars have a `size`, which counts elements without assigning positions.

```fa
let numbers = [3, 1, 2]
console.log(numbers.length, numbers.isEmpty()) -- 3 false
console.log(numbers.includes(2), numbers.indexOf(2)) -- true 2
console.log(numbers.find((n) => n > 2)) -- 3
console.log(numbers.filter((n) => n > 1)) -- [3, 2]
console.log(numbers.map((n, i) => n * i)) -- [0, 1, 4]
console.log(numbers.reduce((total, n) => total + n, 0)) -- 6
console.log(numbers.sum()) -- 6
console.log(numbers.every((n) => n > 0), numbers.some((n) => n > 2))
```

`indexOf` returns an optional index. `find` gives the first match or `none`. An array or set supplies an optional reference, like `get` on an array. A set element is read-only. For a map the result is an owned pair of the key and value.

The type `(Integer in numbers)?` says that the reference may designate an integer in `numbers`. Check for a match before writing through it.

```fa
mutable numbers = [2, 5, 6]
let saved = numbers.find((n) => n > 4)
use first: (Integer in numbers)? = numbers.find((n) => n > 4)
if first is not none {
	first += 2
}
console.log(saved, numbers) -- 5 [2, 7, 6]
```

`find`, `some` and `every` stop once the result is known. On an empty collection they give `none`, `false` and `true` respectively. Those of [`std.parallel`](/advanced/concurrency#parallel-functions) may call their function on every element.

`keyedBy` gives a [`Map`](/collections/maps) of the items, in the order of the array, by the keys that its callback computes. Each item needs a key of its own: two equal keys stop the program.

```fa
type Animal = { id: Integer, name: String }

let animals: Array<Animal> = [
	{ id = 7, name = "cow" }
	{ id = 3, name = "pig" }
]
let animalsById = animals.keyedBy((animal) => animal.id)
console.log(animalsById.get(3)?.name) -- pig
```

### Callback arguments

The callback can omit trailing parameters. `reduce` receives the accumulator before the arguments in this table and returns the initial value on an empty collection.

| Collection | Arguments to `map`, `filter`, `find`, `some`, `every` | `map` result | `filter` result |
| --- | --- | --- | --- |
| `Array`, `GrowingArray`, `InlineArray` | `(item, index)` | `Array` | `Array` |
| `Set`, `GrowingSet` | `(item)` | `Array` | `Set` |
| `Map`, `GrowingMap` | `(key, value)` | `Map` with the same keys | `Map` |

Mapping a set can produce duplicate values. Write `Set.from(set.map(transform))` to keep one of each. A map transforms its values while preserving the keys. Pools and columnars supply the item alone, and an ordered columnar will also supply an index.

A thrown error stops the traversal. As with other [throwing calls](/values/errors), propagate it with `try` or handle it with `catch`.

```fa
type BadValue = Errors { Negative }
function checked = (n: Integer): Integer throws BadValue => {
	if n < 0 { throw BadValue.Negative }
	n
}
let inputs = [2, -1, 4]
let result = inputs.map(checked) catch _ => [100]
console.log(result) -- [100]
```

`sum()` adds numeric items in their base type and gives zero on an empty collection. Overflow follows the usual [arithmetic rules](/operations/arithmetic).

### Ordering and deletion

`reverse` and `sort` return new arrays. `sort()` uses the natural order of ordered items, comparing numbers numerically. A custom comparator returns a negative number when the first argument comes first and a positive number when the second comes first. Zero or `NaN` means they are equivalent. Sorting is stable, so equivalent items keep their original order.

```fa
let numbers = [3, 1, 2]
console.log(numbers.reverse()) -- [2, 1, 3]
console.log(numbers.sort()) -- [1, 2, 3]
console.log(numbers.sort((a, b) => b - a)) -- [3, 2, 1]
```

Only the sign of this number is read, so the difference of two items is [exact](/values/numbers#ranges-through-arithmetic), even when their type has no negative number. This also holds for each branch of an `if` or a `when` that ends the comparator. Only a difference of `Int128` or `UInt128` has no wider type to go to: outside the range of its items, it [stops the program](/values/numbers#overflow). Compare such items with `<` instead.

```fa
type Player = { age: UInt8, score: UInt32 }
let players: Array<Player> = [
	{ age = 30, score = 5 }
	{ age = 20, score = 9 }
	{ age = 30, score = 2 }
]
let ranked = players.sort((a, b) =>
	if a.age == b.age { a.score - b.score } else { a.age - b.age }
)
console.log(ranked.map((player) => player.score)) -- [9, 2, 5]
```

Use the in-place methods to change a mutable array. Removing items inside a loop over the array is a compile error. `deleteWhere` takes a predicate on the item alone, with no index. On maps it takes the key and value.

```fa
mutable numbers = [3, 1, 2]
numbers.sortInPlace()
numbers.reverseInPlace()
numbers.deleteWhere((n) => n < 2)
console.log(numbers) -- [3, 2]
```

If a predicate throws, earlier deletions remain in effect. The item under examination and unvisited items remain present. A throwing comparator can leave earlier exchanges visible after `sortInPlace`.

The compiler currently evaluates chained method calls separately. Fusing [pure](/functions/defining-functions#pure-functions) transformations into a single pass is a planned optimization. See [iterating with methods](/control-flow/loops#iterating-with-methods).

### Effects of the methods

The [effects](/functions/defining-functions) below describe the [reference rules](/advanced/reference-checking).

| Method | Effect |
| --- | --- |
| `push`, `insert`, `clear`, `reserve` | `mutates self` |
| `sortInPlace`, `reverseInPlace`, `deleteWhere` | `mutates self` |
| `delete(index)`, `take(index)` | `invalidates self[index..]` |
| `pop` | `invalidates self[self.length - 1]` |
| `array[index] = value` | `mutates self[index]` |
| `length`, `capacity`, `get`, `includes`, `indexOf`, `find`, `filter`, `map`, `reduce`, `every`, `some`, `sort`, `reverse` | none |

`invalidates` implies `mutates`. Writing an item preserves references to it and other items. It invalidates references into memory the old item owned, such as string slices and nested array elements. A flat item like an `Integer` has no such memory. See [mutations](/advanced/owned-references#mutations). Effect paths use the values before the call, so `self.length - 1` refers to the previous last item and popping an empty array invalidates nothing.

Passing an item to a method that mutates its own array can cause an aliasing error. For example, `users.push(users[0])` could move the item while reading it. For a scalar item, write `let first = users[0]` and then `users.push(first)`. To add the items of an array at its own end, write `users.push(...copy users)`. See [arguments that alias](/advanced/reference-checking#arguments-that-alias).

## How it works

The native target keeps items **contiguous**, in a single block with a length and capacity. The following costs describe operations on that storage.

- Indexing takes one memory access and iteration reads the block from start to end.
- `push` appends when capacity allows. Otherwise it allocates a block twice as large and moves every item there. Doubling keeps the average cost constant. A `push` of several items allocates once at most.
- `insert` and `delete` shift subsequent items by one position.
- `pop` shrinks the length.

| Operation | Cost |
| --- | --- |
| `array[index]`, `get`, `pop` | constant |
| `push` | constant on average for each item |
| `insert`, `delete(index)` | linear in the number of items after `index` |
| `includes`, `indexOf`, `find` | linear |

Reserve the capacity with `from` or `reserve` when you know it, to skip the intermediate reallocations (see [capacity and reservation](#capacity-and-reservation)). When references must survive `push`, use a [`GrowingArray`](/collections/growing-collections), which never moves its items.

## Smart bound checks

Fa tracks collection lengths and possible index ranges. The [range analysis](/values/numbers#range-analysis) specifies the proofs every compiler must accept. A [contract](/functions/contracts#extracting-a-check) can carry an index bound across a call. Writing an element preserves length facts. A call that can change the length loses those facts and may supply new ones on success.

Consider the following forms of indexing in Rust.

```rs
let mut array = vec![1, 2, 3];

// returns an Option<i32>
let first = array.get(0);

// unsafe
let first = unsafe { array.get_unchecked(0) };

// bounds-checked at runtime
let first = array[0];
```

In Fa the compiler knows the initial length and can eliminate the check. It rejects `array[3]` here because there are only three items.

```fa
mutable array = [1, 2, 3]
let first = array[0]
console.log(first) -- 1
```

A [ranged integer](/values/numbers#limiting-the-values-of-an-integer) can carry the same proof.

```fa
function at = (index: Integer where self is in 0..=2): Integer => {
	let array = [1, 2, 3]
	array[index]
}
console.log(at(2)) -- 3
```

When the index might fall outside the array, indexing throws `IndexError` on a miss. Propagate it with `try`, handle it with `catch` or use `get` for an optional.

```fa
function readValue = (array: Array<Integer>, index: Integer): Integer
	throws IndexError
=> try array[index]

let array = [1, 2, 3]
let caught = readValue(array, 5) catch _ => 0
let fallback = array.get(5) ?? 0
console.log(caught, fallback) -- 0 0
```

Destructuring an array whose length is unknown can fail the same way. Use `try let` to propagate the error.

```fa
function firstTwo = (values: Array<Integer>): Integer throws IndexError => {
	try let [first, second] = values
	first + second
}
console.log(firstTwo([3, 4]) catch _ => 0) -- 7
```

The same indexing syntax works for proven and uncertain bounds. Its signature tells you when it can fail.

:::implementation
## Implementation details

### Level 1

An [array type](../../design/checker.md#524-arrays) specifies its items and storage. The length of a local array participates in the same proofs as an integer. A signed index is checked against the length before a negative index is normalized. The error retains the original index. An uncertain `get` gives `none` on a miss, including when the item type is already optional. Slice endpoints are evaluated once, in source order.

The [IR](../../design/intermediate-representation.md#array-operations) has typed array constructors, indexed places, slices and operations that can change the array. A loop reads its source once. Its binding can write the current item of a mutable place. The checker prevents a change to the structure during iteration. A sum uses a loop in the numeric base type and follows the selected overflow policy.

The interpreter uses copy-on-write storage. JavaScript uses dense arrays and copies when sharing would expose a later write. Both engines return an independent slice. They evaluate capacity hints once and report the active length as the capacity of an ordinary array.

[Ordering tests](../../conformance/level-1/array-methods/order.fa) distinguish the copy methods from in-place changes. Sorting is stable. Strings compare by UTF-16 code unit. Numbers compare by value, with equal signed zeros and NaNs last.

### Level 2

The [checker](../../packages/checker/src/callbacks.rs) evaluates a receiver and callback once. It builds checked loops for traversal and calls the callback through its typed signature. [Array examples](../../conformance/level-2/array-callbacks.fa) exercise omitted arguments, short-circuiting, captures and empty inputs. [Errors](../../conformance/level-2/callback-errors.fa) stop the loop through the ordinary error path.

[Comparator sorting](../../packages/checker/src/array_methods/order.rs) uses stable adjacent exchanges, and [computes the order](../../conformance/level-2/comparator-differences.fa) like an operand of a comparison. [Predicate deletion](../../packages/checker/src/callbacks/delete.rs) commits each removal before the next test. Every engine executes the resulting IR. The checker uses length facts for [destructuring](../../conformance/level-2/destructuring/arrays.fa) and preserves source order for [spreads](../../conformance/level-2/tables/spreads.fa).

### Level 3

[References and views](../../conformance/level-3/references/views.fa) keep the selected bounds. [Changes to a collection](../../packages/checker/src/array_methods.rs) invalidate the affected places. A [stored selection](../../conformance/level-3/moves/last-lookup.fa) can consume a last-use collection on a successful lookup. [Building another collection](../../conformance/level-3/moves/collection-consume.fa) checks ownership of the items it retains. Comparator sorting uses `array.swap` so that [resources change slots](../../conformance/level-3/destroy/order.foreign.fa) without running a destructor.

### Native target

An array is a [header and one block of items](../../design/native-code.md#arrays). An insertion into a full block doubles it. A view is a header without a block of its own, so a slice copies its items only when the program stores it.

### Later work

A native array will reserve the room that a storage hint asks for. See the [reservation decision](../../design/decisions.md#reservation-is-a-storage-hint).
:::
