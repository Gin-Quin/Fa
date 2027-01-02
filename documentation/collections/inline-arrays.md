# Inline arrays

An `InlineArray<Item, capacity>` is an ordered list with room for at most `capacity` items. It allows duplicates and stores its items inside its owner. It never grows beyond its declared capacity or spills into a heap buffer.

Use an inline array for a small, bounded list, such as four neighbours or a short history. Use an [Array](/collections/arrays) when the number of items can grow without a fixed bound. A [CArray](/advanced/foreign-code) has exactly its declared count of initialized items. An inline array can start empty and change length.

:::note
Inline arrays support references, explicit mutation effects and cleanup of their initialized items. Storage inside the enclosing value is planned.
:::

## Construction

The capacity is a nonnegative integer known at compile time. Zero is allowed. Write a list literal whose items fit.

```fa
mutable scores: InlineArray<Integer, 4> = []
mutable names: InlineArray<String, 3> = ["Ada", "Ada"]
let empty: InlineArray<Integer, 0> = []
```

Without an expected inline-array type, a list literal constructs an ordinary `Array`. A literal that exceeds the expected capacity is a compile-time error. Remove items or increase the capacity.

Only the first `length` slots contain values. Unused slots are never initialized and their items' constructors and destructors do not run.

The capacity can also be a constant expression or a compile-time parameter.

```fa
function empty = <Item, capacity: UInt32>(): InlineArray<Item, capacity> => []
let values = empty<Integer, 4>()
```

The implementation accepts capacities from 0 through 4,294,967,295. A capacity parameter must be constrained to that range, for example with `UInt32`.

## Reading and writing

`length` is the current number of items, between zero and `capacity`. `capacity` is the declared bound and never changes. Indexing, negative indices, `get`, iteration and item assignment follow the rules of an [Array](/collections/arrays).

```fa
mutable values: InlineArray<Integer, 4> = [10, 20]
console.log(values.length, values.capacity) -- 2 4
console.log(values[0], values[-1]) -- 10 20
console.log(values.get(3)) -- none
values[1] = 30
for value in values { console.log(value) }
```

A proven index needs no check. An index certainly outside the initialized prefix is rejected at compile time. Otherwise indexing throws `IndexError`. Use `try`, `catch`, or `get`.

### Spreads and callbacks

A spread contributes each of its items to the initialized prefix. The same capacity bound applies to the complete literal. Traversal callbacks receive the item and its index. `map` and `filter` return ordinary arrays.

```fa
let source = [2, 3]
let items: InlineArray<Integer, 4> = [1, ...source]
let indexed: Array<Integer> = items.map((n, i) => n + i)
console.log(items.length, items.capacity, indexed) -- 3 4 [1, 3, 5]
```

## Adding and removing items

- `push(...values)` appends items and returns nothing. Like the `push` of an [array](/collections/arrays#adding-and-removing-items), it takes several items and spread collections.
- `pop()` removes and returns the last item, or `none` when empty.
- `delete(index)` destroys the indexed item and shifts the following items left.
- `take(index)` removes and returns the indexed item, shifting the following items left.
- `clear()` destroys all initialized items and sets the length to zero.

`delete` and `take` use the same index checks and negative indices as indexing. There is no `reserve` or operation that changes the capacity.

### When the list is full

When room is proven by the compiler's [range analysis](/values/numbers#range-analysis), `push` needs no check and throws nothing.

```fa
mutable values: InlineArray<Integer, 2> = []
values.push(7)
values.push(7)
```

A push to a list that is certainly full is a compile-time error. Remove an item or choose a larger capacity. When the compiler cannot prove there is room, `push` throws `CapacityError.InlineFull`. Propagate it with `try` or handle it with `catch`. There is room for all the items of the call or for none of them: a failure leaves the list unchanged.

```fa
function append = (source: InlineArray<Integer, 4>, value: Integer): Integer
	throws CapacityError
=> {
	mutable items = source
	try items.push(value)
	items.length
}
let result = append([1, 2, 3], 4) catch _ => 0
console.log(result) -- 4
```

A function that only appends to an inline array can limit its declared effect to the length.

```fa
function append = (values: InlineArray<Integer, 4>, value: Integer)
	throws CapacityError mutates values.length => {
	try values.push(value)
}
```

An item's construction may itself throw. The item is published and the length increases only after its construction succeeds. An error destroys the partial item and leaves the existing prefix intact.

The compiler uses its existing length and index facts. A bounded loop alone does not establish the evolving length of an arbitrary list. Keep `try` unless those facts prove room for every push.

## References and effects

`push` never moves an existing item, so references to items survive it. Removing items invalidates the places that cease to exist or shift.

| Operation | Effect |
| --- | --- |
| `push` | `mutates self.length` |
| `pop` | `invalidates self[self.length - 1]` |
| `delete(index)`, `take(index)` | `invalidates self[index..]` |
| `clear` | `mutates self` |
| `self[index] = value` | `mutates self[index]` |
| `length`, `capacity`, `get`, iteration | none |

Effects use the values before the call. Popping an empty list invalidates nothing. Writing an item preserves its place and invalidates references into its previous owned contents. Replacing the entire list invalidates all its old item references. Iteration permits item writes but prohibits changing the length or order.

## Ownership and values

An inline array propagates the structure or unique [ownership category](/advanced/memory-management) of its items. Structure items make a structure, and unique items make a unique owner. Otherwise it is an ordinary value, even when its items are synchronization handles. Each handle keeps its identity. Inline storage alone does not require `copy`. Copy a structure explicitly when keeping both owners. Move unique values instead. Copies visit only the initialized prefix and retain the declared capacity. Removed items are destroyed exactly once, unless `pop` or `take` transfers them to a new owner.

[Type reflection](/types/types-at-runtime) describes an inline array as `Schema.InlineArray { item, capacity }`. `TypeFromSchema` preserves both parts of its type and validates the capacity against the same 0…4,294,967,295 range as a written type.

Items must be owned. Bounded lists of links require the separately declared link-field contract.

Equality compares the length and corresponding initialized items in order. Unused slots do not participate. Printing uses the usual array form, such as `[10, 30]`. JSON writes an ordinary JSON array. Reading JSON into an inline-array type checks both its items and the capacity and reports `JsonError` if they do not fit.

:::implementation
## Implementation details

### Level 1

The [checker](../../packages/checker/src/arrays.rs) evaluates a constant capacity from 0 through 4294967295. The type retains that capacity. The IR needs only the initialized items and the integer constant where the program observes capacity. The interpreter and JavaScript use their ordinary array storage.

An oversized literal or a push to a known full array gives `CL062`. An uncertain push checks the length that the array would have and fails with `CapacityError.InlineFull` before changing the array. A proven push needs no branch. The [programs](../../conformance/level-1/inline-arrays/) cover failure, copying, indexing and the empty prefix.

### Level 2

A generic application supplies the capacity before checking the specialized array type. [Spreads](../../conformance/level-2/tables/spreads.fa) preserve the bound. [Traversal](../../packages/checker/src/callbacks.rs) shares the ordinary array path.

### Level 3

The [checker](../../packages/checker/src/array_methods.rs) distinguishes a stable push from a replacement. A [reference to an item](../../conformance/level-3/references/growing-items.fa) survives a push. A [reference to the array](../../conformance/level-3/destroy/replace-alias.foreign.fa) survives replacing its contents. The initialized prefix determines the sequence of destructors.

### Native target

The first item takes a block for the whole capacity, so no `push` moves an item. The [programs](../../conformance/ir/level-3/inline-references.ir) hold references across them.

### Later work

Reserve the slots inside the aggregate and use the smallest unsigned length that can represent the capacity. Only the prefix below that length holds live items. Copying, moving and error cleanup must respect this boundary. A recursive item needs indirection to keep its layout finite.
:::
