# Pools

Like every collection, this type moves at a proven last use. Keeping both owners requires `copy value`. Storing its elements follows their own ownership category, and borrowing an element never copies it. See [structures](/advanced/memory-management#structures).

A `Pool` stores unordered values with no uniqueness constraint. It is the collection to reach for when you need many objects to live somewhere and stay referenceable.

> Other languages call this an *object pool*, a *slab*, a *hive* (C++26 `std::hive`) or an *arena*.

Insertion is fast, and stored objects keep a **stable address** even as the pool grows (see [how it works](#how-it-works)).

```fa
type Human = { name: String, age: Integer }

mutable pool: Pool<Human> = []

use john = pool.add({ name = "John", age = 20 })
use jane = pool.add({ name = "Jane", age = 21 })
pool.add({ name = "John", age = 22 })

for human in pool {
	console.log(human.name) -- "John", "Jane", "John", in no guaranteed order
}
```

`add` returns a **reference** to the stored value. Bind it with `use` to reach the object later. A `let` binding would copy the value, and modifying the copy would leave the pool untouched.

```fa
john.age += 1 -- modifies the Human stored in the pool
```

An object literal given to `add` is built **directly in the pool** without first copying a temporary. Keep the reference with `use`.

```fa
type Point = { x: Integer, y: Integer }

mutable points: Pool<Point> = []

use point = points.add({ x = 3, y = 4 }) -- the stored point
point.x += 1 -- modifies the stored point
```

With `let`, the point is built in the pool, then copied out of it.

```fa
let point = points.add({ x = 3, y = 4 }) -- an independent copy
```

With several elements or a [spread](/collections/arrays#adding-and-removing-items) collection, `add` returns nothing.

```fa
let others = [{ x = 5, y = 6 }, { x = 7, y = 8 }]
points.add({ x = 1, y = 2 }, ...others)
console.log(points.size) -- 5
```

A value with more fields than the element type is copied into the pool, and its extra fields are dropped. See [collections of supersets](/advanced/structural-typing#collections-of-supersets).

Storage can be planned with `from(source, capacity = n)`, the read-only `capacity` property and `reserve(additional)`. See [capacity and reservation](/collections/arrays#capacity-and-reservation) for the shared rules and effects.

A pool has the [callback methods](/collections/arrays#callback-arguments) of an array, without the index: `map`, `filter`, `reduce`, `find`, `some`, `every` and `keyedBy`. `map` and `filter` give an `Array`. `includes`, `sum`, `isEmpty` and `values` work as for the other collections. `pool[0]`, `get`, `indexOf` and the methods that order the items don't exist, since an element has no position.

## Removing

Remove a value with `delete`, passing a reference to it.

```fa
type Human = { name: String }
mutable pool: Pool<Human> = []
use john = pool.add({ name = "John" })
use jane = pool.add({ name = "Jane" })

pool.delete(john)

console.log(jane.name) -- jane is another element
console.log(john.name) -- error: REF001
```

`delete` returns nothing. `take(element)` removes the element the same way and returns it.

Deleting a value leaves the others in place. `delete(element)` declares `invalidates element`, which invalidates the references that may designate the deleted value, and only them. The compiler knows that `john` and `jane` are different elements. A reference returned by `add` is distinct from every reference that existed before that `add` (see [may designate](/advanced/reference-checking#may-designate)).

When the compiler can't prove that a reference designates another element, it is invalidated too, and must be declared again before it is used.

```fa
type Human = { name: String, age: Integer }
mutable pool: Pool<Human> = []
use jane = pool.add({ name = "Jane", age = 31 })
use someone = pool.find((human) => human.age > 30) -- `(Human in pool)?`

if someone is not none {
	pool.delete(someone)
	console.log(jane.name) -- error: REF001
}

use jane = pool.find((human) => human.name == "Jane") -- declared again
```

`someone` may have been `jane`.

Removing values during a loop over the pool is a compile error, because it would invalidate the iteration. Use `deleteWhere` to select items for removal.

```fa
type Human = { name: String }
mutable pool: Pool<Human> = [{ name = "John" }, { name = "Jane" }]

pool.deleteWhere((human) => human.name == "John")
console.log(pool.size) -- 1
```

A function that removes an element receives the pool and a reference to the element.

```fa
type Human = { name: String }

function dismiss = (humans: Pool<Human>, human: Human in humans)
	invalidates human
=> {
	console.log("goodbye", human.name)
	humans.delete(human)
}

mutable humans: Pool<Human> = []
use john = humans.add({ name = "John" })
dismiss(humans, john)
console.log(humans.size) -- 0
```

`delete` and `take` need a whole element: a field of one is refused, and so is a parameter whose type can also be a part of an element, as `Tree in trees` when a `Tree` holds a `Pool<Tree>` (`REF020`). A local function can remove an object that it takes from the code around it, but not pass it on: it looks for the element again, or receives the collection and the element as parameters.

## Stable references

References into a pool survive insertions.

```fa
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

A pool stores its elements in **pages**. A page is allocated when the previous ones are full, twice as large as the last one, and stays in place. Consequently `add` invalidates nothing.

An **occupancy bitmap**, one bit per slot, tells the live slots from the free ones.

- `add` fills the slot that was freed last, and otherwise appends the element after the last one.
- `delete` marks the slot as free, without moving anything. The pool keeps its pages until it is destroyed, or given another value.
- `for` walks the pages in order, skips the free slots, and reads a page contiguously.

Iteration follows slot order. After a deletion, the next `add` fills the hole. The order is the same on every target, but it says nothing about the age of the elements.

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

## References to an element

A field that refers to an element of a pool is a [relation](/advanced/relations). When the element is deleted, its reverse side finds the fields to clear. Nothing leaves a [`GrowingPool`](/collections/growing-collections), so a relation to its elements needs no reverse side.

:::implementation
## Implementation details

`Pool` and `GrowingPool` have one storage in the [intermediate representation](../../design/intermediate-representation.md), and the checker alone tells them apart. The [pool design](../../design/pools.md) describes the slots, the identity of an element and what each engine does.

- Native code keeps its pages in the segments of a growing array, with a bitmap and a list of the free slots, both created by the first removal. A reference is an address.
- JavaScript uses an array with holes and a list of the free slots. A reference is the element itself, or a slot when the element is a number, a text or another value without identity.
- Equality counts the equal elements on each side, so in the worst case it takes a time that grows with the square of the size.
:::
