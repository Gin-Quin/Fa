# Growing collections

Like every collection, this type moves at a proven last use; keeping both owners requires `copy value`. Storing its elements follows their own ownership category, and borrowing an element never copies it. See [structures](/advanced/memory-management#structures).

A growing collection only ever accepts new elements. Nothing is removed until the whole collection is destroyed.

Giving up removal buys a strong guarantee: **any reference to an item stays valid for the entire lifetime of the collection**. A reference never has to be declared again, even after the collection has grown. Only the references *into* an item, like the slices of its strings, are invalidated when the item itself is replaced (see [mutations](/advanced/owned-references#mutations)).

Giving up removal also makes them **faster**: there is no free slot to track and none to skip, so adding an element is a single write after the last one, and iterating reads dense memory, with no occupancy test. See [how it works](#how-it-works).

Storage can be planned with `from(source, capacity = n)`, the read-only `capacity` property and `reserve(additional)`. See [capacity and reservation](/collections/arrays#capacity-and-reservation) for the shared rules and effects.

## When to use one

Growing collections suit data that accumulates until it is all discarded at once:

- a chat application storing messages,
- a parser accumulating tokens from an input stream,
- a logger accumulating log lines,
- a compiler's arena of syntax nodes.

## Available variants

Every standard collection has a growing counterpart, except `OrderedColumnar`:

- `Array` → `GrowingArray`
- `Set` → `GrowingSet`
- `Map` → `GrowingMap`
- `Pool` → `GrowingPool`
- `Columnar` → `GrowingColumnar`

They are created like any other collection, from a list literal typed by the context, or with `from` (see [creating collections](/collections/arrays#creating-collections)).

The methods are identical, minus the ones that remove or move elements: no `delete`, no `take`, no `deleteWhere`, no `pop`, no `clear`, and for `GrowingArray` no `insert`, `sortInPlace` or `reverseInPlace`. None of the remaining methods declares the `invalidates` effect, and adding an element only declares `mutates self.length` (`GrowingArray`) or `mutates self.size` (the others), which invalidates nothing.

| Collection | Operation | Effect |
| --- | --- | --- |
| `GrowingArray` | `push` | `mutates self.length` |
| | `array[index] = value` | `mutates self[index]` |
| `GrowingMap` | `map[key] = value` | `mutates self[key], self.size`: it may add the key |
| | `getOrInsert` | `mutates self.size` |
| `GrowingSet` | `add` | `mutates self.size` |
| `GrowingPool`, `GrowingColumnar` | `add` | `mutates self.size`: returns a reference, distinct from every existing one |
| all of them | `reserve(additional)` | `mutates self.capacity` |

Since their elements never move, `reserve` only allocates: it invalidates nothing.

Writing an element or a value replaces it: the references to it stay valid, and only the references into the memory the old value owned are invalidated. As in a `Set` and a `Map`, the values of a `GrowingSet` and the keys of a `GrowingMap` are read-only.

## Example

```fa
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

Note the `use`: `add` returns a reference into the collection, and `let` would copy it, leaving the stored value untouched.

## Comparison with the standard collections

```fa
mutable array: Array<Human> = [{ name = "Ana", age = 30 }]
use first = array[0]
array.push({ name = "Bao", age = 25 })
console.log(first.name) -- error: `first` was invalidated by `array.push`: declare it again with `use first = array[...]`

mutable growing: GrowingArray<Human> = [{ name = "Ana", age = 30 }]
use firstGrowing = growing[0]
growing.push({ name = "Bao", age = 25 })
console.log(firstGrowing.name) -- "Ana", guaranteed valid
```

`Array.push` declares `mutates self`, which invalidates every reference into the array; `GrowingArray.push` only declares `mutates self.length`. The compiler enforces this difference: it is part of the type, not a convention.

Because their elements never move, a `GrowingPool` and a `GrowingColumnar` are among the collections that can hold the objects linked by [relations](/advanced/relations), with `Pool` and `Columnar`.

## How it works

Each growing collection is its standard counterpart without the machinery that removal needs:

| Collection | Storage | Difference with the standard collection |
| --- | --- | --- |
| `GrowingArray` | **segments** whose size doubles, for example 8 items, then 8, 16, 32… | `push` never moves the items: a full segment is kept, and a new one is added. Reading `array[index]` finds the segment with a few bit operations. |
| `GrowingPool` | pages, filled one after the other | No occupancy bitmap and no free slots: `add` writes after the last element, and iteration reads every slot. |
| `GrowingColumnar` | columns split into pages, filled one after the other | Same as `GrowingPool`, column by column. |
| `GrowingMap` | entries in pages, plus an index | No free slots among the entries, which are dense. |
| `GrowingSet` | values in pages, plus an index | Unlike a `Set`, whose values are stored in the hash table and move when it grows, the values live in stable pages, and the index holds their slot numbers: references survive insertions. `includes` reads one more place in memory than in a `Set`. |

A `GrowingArray` is a little slower to index than an `Array`, since it has to find the segment first, but iterating over it is as fast. A `GrowingArray` created with a `capacity` (`GrowingArray<Integer>.from([], capacity = 1000)`) holds that many items in its first segment: as long as it stays within its capacity, it is a single block, indexed as directly as an `Array`, and it keeps growing by segments past it. The other growing collections are faster than their standard counterparts, except `GrowingSet`, which trades some `includes` speed for stable references.

## Freeing the memory

A growing collection is destroyed like any other value: at the end of its scope, or when the value that owns it is destroyed. Storage is freed page by page. Elements owning strings, collections, resources, handles or relation bookkeeping still need their own cleanup; ordinary flat data and link fields need no element destruction walk.

```fa
function parse = (source: String): SyntaxTree => {
	mutable tokens: GrowingArray<Token> = []
	-- ... fill `tokens`, hold references into it freely ...
	return buildTree(tokens)
} -- token storage is released here, with owned payload cleanup when needed
```

To keep the data beyond the scope, return the collection itself rather than references into it.

## Emptying a growing collection

There is no `clear`: no method of a growing collection invalidates a reference. To empty one, assign an empty collection to it:

```fa
mutable tokens: GrowingArray<Token> = []

for line in lines {
	tokens = [] -- empties `tokens`: its memory is kept for the next line
	for word in line.split(" ") {
		tokens.push(Token { text = word })
	}
	console.log(tokens.length)
}
```

The assignment replaces the whole collection, so, like any assignment, it invalidates the references into the old one. The memory of the collection is not released: the next elements reuse it, which makes a growing collection a good buffer to fill again and again. It is released when the collection is destroyed.

## Links and index limits

`GrowingPool<Item, Index = UInt32>` and `GrowingArray<Item, Index = UInt32>` accept `UInt8`, `UInt16`, `UInt32` or `UInt64` as Index. This parameter belongs to the target collection and is part of its type; every stored incoming [link](/advanced/relations#links-without-a-reverse-side) uses that width. Abstract over Index with a generic parameter; collections of different widths are not interchangeable mutable views. `reserve` changes available storage, never the width or the limit.

For example, this chain chooses a 16-bit index for every link into its pool:

```fa
-- Acceptance: Index and stored links are implemented in subsequent link slices.
type Chain<Item, Index = UInt16> = {
	nodes: GrowingPool<Node, Index> = []
	link head: (Node in nodes)? = none
	type Node = {
		value: Item
		link next: (Node in nodes)? = none
	}
}
mutable chain: Chain<Integer> = {}
use first = chain.nodes.add({ value = 7 })
chain.head = first
let independent = copy chain
first.value = 9
console.log(independent.head?.value) -- 7: its head points into its own pool
```

A link denotes an initialized **whole element**, including a whole union element after narrowing. Its target cannot be a subfield, slice, union payload, GrowingMap value or GrowingSet key. GrowingColumnar is outside this first link contract. Source holders may live in an owning Array: only the target needs stable places.

The maximum count is 255 for UInt8, 65,535 for UInt16, 4,294,967,295 for UInt32, and 18,446,744,073,709,551,615 for UInt64, additionally limited by the target's usable address space. The limit counts elements, not bytes. A statically impossible size is a compile error. Otherwise `add`, `push`, `reserve` and `from` stop the program with a message naming Index and suggesting a wider type **before publishing** an unrepresentable element. This resource stop remains enabled when arithmetic overflow checks are disabled; it adds no `throws` effect and never widens silently. Test the limit yourself and throw an application error when rejection must be recoverable.

`GrowingPool` iteration is guaranteed to follow **insertion order**. A whole-element replacement preserves its place and that order; all incoming links observe the new value. Replacement writes the new outgoing link fields, including defaults. A union tag change still invalidates borrows into its old payload.

A scalar link and its optional use the same width: absence requires no extra bit. Local references still have the usual representation and checks. Ordered lists of links can use [InlineArray](/collections/inline-arrays), which preserves duplicates and does not spill, or Array for an unbounded list.

A stored link adds a containment condition to replacement: resetting a pool is allowed when all its incoming holders die with it. If a root field or another pool may hold links into it, reset the complete owner instead. Clearing one optional root does not prove every possible holder empty. See [link containment](/advanced/reference-checking#link-containment).

:::implementation
## Implementation details

### Level 1

[`GrowingArray`](../../conformance/level-1/growing-arrays/) has a distinct storage choice in the checked type. Appending and updating items are valid. A call that would remove or relocate items gives `CL040`. A literal gets its storage from context. Conversion between existing arrays uses an explicit constructor.

The active engines share ordinary array operations for length, reads, writes and iteration. A copy has independent contents. Capacity hints are evaluated once. Stable physical addresses become observable when the program can hold references.

### Later work

The [native design](../../design/decisions.md#growingarray-keeps-stable-segments) uses fixed segments so growth never moves an existing item. Iteration traverses live prefixes in order. Resetting the array must release live items while preserving reusable storage when possible.

Growing maps and sets follow their level 2 collections. Their native indices may rehash while stored entries stay in place. Pools and columnars follow at level 7. A stored link must retain its owner and a representable target ordinal across growth.
:::
