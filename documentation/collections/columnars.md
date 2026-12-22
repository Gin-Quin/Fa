# Columnars

:::note
Columnars, ordered columnars and growing columnars are planned for level 7. This page describes their intended semantics and costs. For an indexed collection available at level 2, use an [array](/collections/arrays).
:::

Like every collection, this type moves at a proven last use. Keeping both owners requires `copy value`. Storing its elements follows their own ownership category, and borrowing an element never copies it. See [structures](/advanced/memory-management#structures).

A `Columnar` stores objects **by column**, keeping one contiguous run per field.

In other languages this is called a **struct of arrays**, or a `MultiArrayList` in Zig, and it is a standard **data-oriented design** technique.

Internally, a columnar keeps one column per field of the object type, split into pages like a [`Pool`](/collections/pools) (see [how it works](#how-it-works)).

Storage can be planned with `from(source, capacity = n)`, the read-only `capacity` property and `reserve(additional)`. See [capacity and reservation](/collections/arrays#capacity-and-reservation) for the shared rules and effects.

## When to use one

A columnar pays off when you repeatedly read a *few* fields across *many* objects. Those fields are contiguous in memory, so a traversal can skip the others. This pattern occurs in in-memory databases, game entity systems and analysis of large datasets.

```fa planned
mutable columnar: Columnar<Human> = []

columnar.add({ name = "John", age = 20 })
columnar.add({ name = "Jane", age = 21 })
columnar.add({ name = "John", age = 22 })

-- iterating whole objects works, but is slower than an array,
-- because each object has to be gathered from its columns
for human in columnar {
	console.log(human.name)
}

-- extracting only the fields you need is where a columnar wins
for { name, age } in columnar {
	console.log("{name} is {age}")
}
```

Extracting a single field reads one contiguous run of memory.

```fa planned
mutable total = 0

for { age } in columnar {
	total += age
}
```

## References

Like a [`Pool`](/collections/pools), a `Columnar` gives stable references to its elements. Bind the reference returned by `add` with `use`. A `let` binding copies the element.

```fa planned
use john = columnar.add({ name = "John", age = 30 })

columnar.add({ name = "Jane", age = 28 }) -- does not move `john`

john.age += 1
```

A reference into a columnar points at fields spread across several columns. This is invisible in your code, but means copying an element out of a columnar costs a gather.

`delete` takes a reference, and declares `invalidates element`. As in a [pool](/collections/pools#removing), it invalidates the references that may designate the deleted element, and only them. `deleteWhere` and `clear` declare `mutates self`. Every local reference into the columnar must be declared again before it is used.

| Operation | Effect |
| --- | --- |
| `add` | `mutates self.size` and returns a fresh reference |
| `delete(element)`, `take(element)` | `invalidates element` |
| `deleteWhere`, `clear` | `mutates self` |
| `reserve(additional)` | `mutates self.capacity` |

```fa planned
use jane = columnar.add({ name = "Jane", age = 28 })

columnar.delete(john)
console.log(john.name) -- error, deletion invalidated john
console.log(jane.name) -- jane is another element
```

Because its elements never move, a `Columnar` is one of the collections that can hold the objects linked by [relations](/advanced/relations).

`columnar.size` is the number of elements. Its elements have no positions.

## Ordered columnars

`OrderedColumnar` stores each column in an `Array` and keeps its elements in insertion order. Use it when iteration order matters. Its elements have positions, so its interface is the one of an [`Array`](/collections/arrays), with `add` to append. It has a `length`, indices, `delete(index)`, `take(index)`, `pop` and the index in loops (`for human, index in orderedColumnar`) and callbacks.

```fa planned
mutable orderedColumnar: OrderedColumnar<Human> = []

orderedColumnar.add({ name = "John", age = 20 })
orderedColumnar.add({ name = "Jane", age = 21 })
orderedColumnar.add({ name = "John", age = 22 })

orderedColumnar.delete(1) -- deletes the element at index 1
```

Removing an element has to shift the rest of every column, which is expensive on a large collection. A plain `Columnar` removes in constant time but does not preserve order.

Because its columns are arrays, an `OrderedColumnar` behaves like an `Array` for references. `add` may reallocate the columns, so it declares `mutates self`, and `delete(index)` shifts the elements after `index`, so it declares `invalidates self[index..]`. For the same reason, it can't hold the objects linked by relations, and it has no growing counterpart.

| Operation | Effect |
| --- | --- |
| `add` | `mutates self` and returns a reference to the new element |
| `columnar[index] = value` | `mutates self[index]` |
| `delete(index)`, `take(index)` | `invalidates self[index..]` |
| `pop` | `invalidates self[self.length - 1]` |
| `deleteWhere`, `clear`, `reserve` | `mutates self` |

## How it works

A columnar is a [pool](/collections/pools#how-it-works) whose pages are split by field. A page holds a fixed number of slots, and one contiguous run per field. For example, the `age` values can be followed by the `name` values. An element has the same slot number in every column, and a reference to an element is that slot number.

- `add` takes a free slot, from the first page that has one, or appends after the last slot. It writes each field into its column.
- `delete` marks the slot as free in the page's **occupancy bitmap**, shared by all the columns. Nothing moves.
- `for { age } in columnar` reads only the `age` runs, page after page, and skips the free slots with the bitmap. This layout enables vectorization.
- `for human in columnar` reads every column at the same slot to rebuild each element. This *gather* is the operation that makes reading whole objects slower than with an array.

An `OrderedColumnar` keeps one [`Array`](/collections/arrays#how-it-works) per field. The columns are dense and in insertion order. Adding may reallocate them and deleting shifts them.

A [`GrowingColumnar`](/collections/growing-collections) has no free slots and no bitmap. Its columns are always dense.

## Choosing between an array and a columnar

| | `Array<Human>` | `Columnar<Human>` |
| --- | --- | --- |
| Read whole objects | fast | slower |
| Read one field over many objects | slower | fast |
| Append | fast | fast |
| Remove | shifts the array | constant time |
| References survive growth | no | yes |

Start with an array. Move to a columnar when you have measured a loop that touches a small part of a large number of objects.

## Resources

- [Andrew Kelley: Practical Data Oriented Design](https://www.youtube.com/watch?v=IroPQ150F6c), by the creator of Zig, explaining the idea and its performance impact.

:::implementation
## Implementation details

### Level 7 design

[Columnars](../../design/compiler-architecture.md#language-levels) need a common slot number across all fields. A page can share occupancy, live count and free slots across its columns. A loop reading one field should visit only that column and skip unoccupied slots. Reading a complete element gathers the fields from the same live slot. References must continue to identify that slot across growth.

An ordered columnar keeps all columns at the same length and shifts them together on deletion. Growing columnars append to a dense prefix. Every engine must preserve the distinct iteration, deletion and reference rules of these collection kinds.
:::
