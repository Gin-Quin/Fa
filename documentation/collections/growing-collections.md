# Growing collections

A growing collection accepts new items and keeps every existing item until the whole collection is replaced or destroyed. Updates can change a stored value.

:::note
`GrowingArray`, `GrowingMap`, `GrowingSet`, `GrowingPool` and `GrowingColumnar` work today, with their references and ownership effects.
:::

A growing collection guarantees that **any reference to an item stays valid for the lifetime of the collection**. Replacing the item invalidates references into memory the old item owned, such as a slice of a string. See [mutations](/advanced/owned-references#mutations).

Under the [structure ownership rules](/advanced/memory-management#structures), a collection moves at its last use. Keeping both owners requires `copy`. Each stored item follows its own ownership category. Borrowing an item leaves its ownership unchanged.

The native design keeps entries dense, so it needs no free slots or occupancy tests. See [how it works](#how-it-works). To request storage, use `from(source, capacity = n)` or `reserve(additional)`. See [capacity and reservation](/collections/arrays#capacity-and-reservation).

## When to use one

Growing collections suit data that accumulates until it is discarded all at once. Typical examples include a chat history, tokens from a parser, lines in a log and a compiler’s arena of syntax nodes.

## Available variants

Every standard collection except `OrderedColumnar` has a growing counterpart.

- `Array` → `GrowingArray`
- `Set` → `GrowingSet`
- `Map` → `GrowingMap`
- `Pool` → `GrowingPool`
- `Columnar` → `GrowingColumnar`

They are created like any other collection, from a list literal typed by the context, or with `from` (see [creating collections](/collections/arrays#creating-collections)).

Growing collections omit methods that remove or relocate items. Calls to `delete`, `take`, `deleteWhere`, `pop` or `clear` are errors. `GrowingArray` also prohibits `insert`, `sortInPlace` and `reverseInPlace`.

The [callback methods](/collections/arrays#callback-arguments) `map` and `filter` construct ordinary collections. Filtering a growing array, map or set produces an `Array`, `Map` or `Set` respectively. Mapping a growing map preserves its keys in a `Map`. Mapping a growing array or set produces an `Array`, and so do mapping and filtering a growing pool. So do `sort` and `reverse` on a growing array.

```fa
let scores: GrowingMap<String, Integer> = [("ana", 5), ("bao", 9)]
let high: Map<String, Integer> = scores.filter((_name, score) => score > 6)
let names: GrowingSet<String> = ["ana", "bao", "ana"]
let lengths: Array<Integer> = names.map((name) => name.length)
console.log(high.get("bao"), lengths.sum()) -- 9 6
```

`push` and the `add` of a growing pool take several items and spread collections, like the `push` of an [array](/collections/arrays#adding-and-removing-items).

Under the [reference rules](/advanced/reference-checking), none of the remaining methods declares `invalidates`. Adding an item only changes the length or size.

| Collection | Operation | Effect |
| --- | --- | --- |
| `GrowingArray` | `push` | `mutates self.length` |
| | `array[index] = value` | `mutates self[index]` |
| `GrowingMap` | `map[key] = value` | `mutates self[key], self.size` |
| | `getOrInsert` | `mutates self.size` |
| `GrowingSet` | `add` | `mutates self.size` |
| `GrowingPool`, `GrowingColumnar` | `add` | `mutates self.size` and returns a fresh reference |
| all of them | `reserve(additional)` | `mutates self.capacity` |

`reserve` can allocate without invalidating existing references.

The values of a `GrowingSet` and the keys of a `GrowingMap` are read-only. Map values can be updated through a mutable loop binding.

## Example

```fa
mutable scores: GrowingMap<String, Integer> = [("ana", 5)]
scores["bao"] = 9
for (_, score) in scores {
	score += 1
}
console.log(scores.get("ana"), scores.get("bao")) -- 6 10
```

A growing pool also lets you keep references across insertions.

```fa
type Human = { name: String, age: Integer }
mutable humans: GrowingPool<Human> = []

use john = humans.add({ name = "John", age = 30 })
use jane = humans.add({ name = "Jane", age = 28 })

-- adding more elements never invalidates existing references
humans.add({ name = "Alice", age = 25 })
humans.add({ name = "Bob", age = 32 })

john.age += 1
console.log(john.age)  -- 31
console.log(jane.name) -- "Jane"
```

Bind the reference returned by `add` with `use`. A `let` binding would copy the value.

## Comparison with the standard collections

```fa
type Human = { name: String, age: Integer }
mutable array: Array<Human> = [{ name = "Ana", age = 30 }]
use first = array[0]
array.push({ name = "Bao", age = 25 })
console.log(first.name) -- error: REF001

mutable growing: GrowingArray<Human> = [{ name = "Ana", age = 30 }]
use firstGrowing = growing[0]
growing.push({ name = "Bao", age = 25 })
console.log(firstGrowing.name) -- "Ana", guaranteed valid
```

`Array.push` declares `mutates self`, which invalidates every reference into the array. `GrowingArray.push` only declares `mutates self.length`. These effects are part of the type.

A `GrowingPool` is iterated in insertion order. Because their elements never move, a `GrowingPool` and a `GrowingColumnar` are among the collections that can hold the objects linked by [relations](/advanced/relations), with `Pool` and `Columnar`. Their elements never disappear either, so a relation to them [needs no reverse side](/advanced/relations#without-a-reverse-side).

## How it works

The following storage choices describe the native design.

| Collection | Storage | Growth |
| --- | --- | --- |
| `GrowingArray` | Segments of 8, 8, 16, 32… items, for example | `push` adds a new segment when the last one fills. |
| `GrowingPool` | Pages filled in sequence | `add` appends after the last item. |
| `GrowingColumnar` | Pages with one run per field | `add` appends after the last element. |
| `GrowingMap` | Dense pages of entries and a separate index | Rebuilding the index leaves entries in place. |
| `GrowingSet` | Dense pages of values and a separate index | Slot numbers in the index keep references valid. |

A segmented array uses a few bit operations to find the segment for an index. Iteration traverses live items in order. With an initial `capacity`, the first segment holds that many items before growth resumes in further segments. A growing set pays one extra indirection on lookup to keep items in place.

## Freeing the memory

A growing collection is destroyed at the end of its scope or when its owner is destroyed. Native storage is freed page by page. Elements owning strings, collections, resources or handles still need cleanup. Flat data needs none.

To keep the data beyond its scope, return the collection itself.

```fa
function tokens = (words: Array<String>): GrowingArray<String> => {
	mutable result: GrowingArray<String> = []
	for word in words { result.push(word) }
	result
}
console.log(tokens(["one", "two"]).length) -- 2
```

## Emptying a growing collection

To empty a growing collection, assign a new empty collection. No method clears the existing items.

```fa
mutable tokens: GrowingArray<String> = []
for line in ["one two", "three"] {
	tokens = []
	for word in line.split(" ") { tokens.push(word) }
	console.log(tokens.length)
}
```

Assignment replaces the whole collection and invalidates references into the old value. The native design retains storage across a reset so that new items can reuse it until destruction.

:::implementation
## Implementation details

### Level 1

[`GrowingArray`](../../conformance/level-1/growing-arrays/) has a distinct storage choice in the checked type. Appending and updating items are valid. A call that would remove or relocate items gives `CL040`. A literal gets its storage from context. Conversion between existing arrays uses an explicit constructor.

The active engines share ordinary array operations for length, reads, writes and iteration. A copy has independent contents. Capacity hints are evaluated once. Stable physical addresses become observable when the program can hold references.

### Level 2

The [checker](../../packages/checker/src/tables.rs) keeps the growing kinds distinct. [Constructors](../../conformance/level-2/tables/constructors.fa) can convert collections explicitly. A growing table shares the corresponding map or set representation in the IR. [Callbacks](../../conformance/level-2/tables/callbacks.fa) use the ordinary traversal rules. The checker rejects [removal](../../packages/checker/tests/cases/tables/delete-where.fa) before lowering.

### Level 3

[Effects on capacity and length](../../conformance/level-3/references/growing-items.fa) remain distinct through a stored function. Reserving space keeps the item references and the length proof. A push can change the length while preserving existing references. The [checker](../../packages/checker/tests/cases/effects/capacity.fa) rejects a push in a function that declares only a capacity change.

### Native target at level 4

A growing array keeps its items in [segments](../../design/native-code.md#growing-arrays) that never move. The [programs](../../conformance/ir/level-3/growing-references.ir) hold references and views across a `push`. An entry of a table has a block of its own, so growing maps and sets need nothing more.

### Later work

Resetting the array must release live items while preserving reusable storage when possible. A growing map or set can rebuild its index independently of the stored entries.
:::
