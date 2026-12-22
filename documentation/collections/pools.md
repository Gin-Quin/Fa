# Pools

:::note
Pools and growing pools are planned for level 7. This page describes their intended semantics and costs. For an indexed collection available at level 2, use an [array](/collections/arrays).
:::

Like every collection, this type moves at a proven last use. Keeping both owners requires `copy value`. Storing its elements follows their own ownership category, and borrowing an element never copies it. See [structures](/advanced/memory-management#structures).

A `Pool` stores unordered values with no uniqueness constraint. It is the collection to reach for when you need many objects to live somewhere and stay referenceable.

> Other languages call this an *object pool*, a *slab*, a *hive* (C++26 `std::hive`) or an *arena*.

Insertion is fast, and stored objects keep a **stable address** even as the pool grows (see [how it works](#how-it-works)).

```fa planned
mutable pool: Pool<Human> = []

use john = pool.add({ name = "John", age = 20 })
use jane = pool.add({ name = "Jane", age = 21 })
pool.add({ name = "John", age = 22 })

for human in pool {
	console.log(human.name) -- "John", "Jane", "John", in no guaranteed order
}
```

`add` returns a **reference** to the stored value. Bind it with `use` to reach the object later. A `let` binding would copy the value, and modifying the copy would leave the pool untouched.

```fa planned
john.age += 1 -- modifies the Human stored in the pool
```

An object literal given to `add` is built **directly in the pool** without first copying a temporary. Keep the reference with `use`.

```fa planned
type Point = { x: Integer, y: Integer }

mutable points: Pool<Point> = []

use point = points.add({ x = 3, y = 4 }) -- the stored point
point.x += 1 -- modifies the stored point
```

With `let`, the point is built in the pool, then copied out of it.

```fa planned
let point = points.add({ x = 3, y = 4 }) -- an independent copy
```

A value with more fields than the element type is copied into the pool, and its extra fields are dropped. See [collections of supersets](/advanced/structural-typing#collections-of-supersets).

Storage can be planned with `from(source, capacity = n)`, the read-only `capacity` property and `reserve(additional)`. See [capacity and reservation](/collections/arrays#capacity-and-reservation) for the shared rules and effects.

## Removing

Remove a value with `delete`, passing a reference to it.

```fa planned
pool.delete(john)

console.log(john.name) -- error, deletion invalidated john
console.log(jane.name) -- jane is another element
```

`delete` returns nothing. `take(element)` removes the element the same way and returns it.

Deleting a value leaves the others in place. `delete(element)` declares `invalidates element`, which invalidates the references that may designate the deleted value, and only them. The compiler knows that `john` and `jane` are different elements. A reference returned by `add` is distinct from every reference that existed before that `add` (see [may designate](/advanced/reference-checking#may-designate)).

When the compiler can't prove that a reference designates another element, it is invalidated too, and must be declared again before it is used.

```fa planned
use someone = pool.find((human) => human.age > 30) -- `(Human in pool)?`

if someone is not none {
	pool.delete(someone)
	console.log(jane.name) -- error, someone may have been jane
}

use jane = pool.find((human) => human.name == "Jane") -- declared again
```

References stored in fields are [relations](/advanced/relations), cleaned up when their target is deleted. This cleanup writes the objects that pointed at the deleted one, and counts as an effect of `delete` (see [reference checking](/advanced/reference-checking#relations)).

Removing values during a loop over the pool is a compile error, because it would invalidate the iteration. Use `deleteWhere` to select items for removal.

```fa planned
pool.deleteWhere((human) => human.name == "John")
```

## Stable references

References into a pool survive insertions.

```fa planned
mutable pool: Pool<Human> = []

use john = pool.add({ name = "John", age = 20 })

-- adding more elements does not move the existing ones
pool.add({ name = "Alice", age = 25 })
pool.add({ name = "Bob", age = 32 })

john.age += 1
console.log(john.age) -- 21, john is still valid
```

Compare with an array, where `push` may reallocate the storage and invalidate every reference into it.

| Operation | Effect | Invalidates |
| --- | --- | --- |
| `add` | `mutates self.size` | nothing |
| `delete(element)`, `take(element)` | `invalidates element`, which implies `mutates self.size` | the references that may designate `element` |
| `deleteWhere`, `clear` | `mutates self` | every local reference into the pool |
| `reserve(additional)` | `mutates self.capacity` | nothing |
| `size`, `capacity`, `find`, `includes`, iteration | none | nothing |

`pool.size` is the number of elements. Its elements have no positions, so there is no index to bound. `Pool<Human>.from([], capacity = 1000)` and `reserve(additional)` allocate the pages for the elements to come up front. Pages never move, so `reserve` invalidates nothing.

Two pools are equal when they hold equal elements the same number of times, in any order. Relation fields are not compared, as for every [equality](/operations/logical#equality) of linked objects. The same holds for columnars.

When you never delete, use a [`GrowingPool`](/collections/growing-collections). Its type guarantees that references stay valid for the whole lifetime of the collection, and it iterates faster, since it has no free slots to skip.

## How it works

A pool stores its elements in **pages** of fixed size. A page is allocated when the previous ones are full, and stays in place. Consequently `add` invalidates nothing.

Each page keeps an **occupancy bitmap**, one bit per slot, which tells the live slots from the free ones.

- `add` fills a free slot when there is one, taking it from the first page that has one, and otherwise appends the element after the last one. Filling the first pages first keeps the elements packed at the start of the pool.
- `delete` marks the slot as free, without moving anything. A page that becomes empty is released.
- `for` walks the pages in order and reads each bitmap 64 slots at a time. A run of free slots costs almost nothing, and a page is read contiguously.

Iteration follows slot order. After a deletion, the next `add` can fill the hole.

| Operation | Cost |
| --- | --- |
| `add` | constant |
| `delete(element)` | constant |
| iteration | linear in the number of slots, close to an array when the pool is dense |
| `find` | linear |

A pool with many deletions and few insertions keeps holes, and iterates a little slower than a dense one. A [`GrowingPool`](/collections/growing-collections) never has holes.

## When to use a pool

A `Pool` suits workloads that need fast insertion and stable references, allow duplicates and can use any iteration order.

Pools are the natural home for the objects of a graph, a scene, or an entity system where objects refer to each other. Because its elements never move, a pool is also a collection that can hold the objects linked by [relations](/advanced/relations).

## Choosing a collection

| Need | Collection |
| --- | --- |
| Ordered list, indexed access | [`Array`](/collections/arrays) |
| Unique values, fast membership | [`Set`](/collections/sets) |
| Key to value | [`Map`](/collections/maps) |
| Many objects, stable references | `Pool` |
| Iterate one field over many objects | [`Columnar`](/collections/columnars) |
| Any of the above, never removing | [growing collections](/collections/growing-collections) |

## Relations or links

A deletable Pool stores persistent references as [relations](/advanced/relations). Inverse maintenance makes deletion safe. A `link` field cannot target `Pool`. The diagnostic says that its elements can disappear and suggests GrowingPool/GrowingArray or a relation with its reverse side. Choosing GrowingPool adds [insertion order and Index limits](/collections/growing-collections#links-and-index-limits), and permits explicit links within a complete owner. Removing a reverse declaration never converts a relation to a link.

:::implementation
## Implementation details

### Level 7 design

[Pools](../../design/compiler-architecture.md#language-levels) need stable slots whose identities distinguish equal elements, including equal scalar values. The shared IR and every engine must distinguish a pool from a set and preserve the identity returned by `add` or `find` through `delete` and `take`.

A paged design can share occupancy information between iteration, free-slot reuse and destruction. Evaluate potentially throwing fields before publishing a slot. Deleting a slot must clean up relation edges, release owned contents once and invalidate old borrows before the slot can be reused. Pool equality compares multiplicities independently of slot order.
:::
