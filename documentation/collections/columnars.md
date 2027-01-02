# Columnars

:::note
`Columnar` and `GrowingColumnar` work today. [`OrderedColumnar`](#ordered-columnars) is planned.
:::

Like every collection, this type moves at a proven last use. Keeping both owners requires `copy value`. Storing its elements follows their own ownership category, and borrowing an element never copies it. See [structures](/advanced/memory-management#structures).

A `Columnar` stores objects **by column**: on the native target, the values of each field stand side by side in memory.

In other languages this is called a **struct of arrays**, or a `MultiArrayList` in Zig, and it is a standard **data-oriented design** technique.

A columnar has the interface and the rules of a [`Pool`](/collections/pools): its elements have no order, never move, and can be referred to while others come and leave. Only the memory layout differs, so you can replace one name by the other and measure.

Storage can be planned with `from(source, capacity = n)`, the read-only `capacity` property and `reserve(additional)`. See [capacity and reservation](/collections/arrays#capacity-and-reservation) for the shared rules and effects.

## When to use one

A columnar pays off when you repeatedly read a *few* fields across *many* objects. The loop then skips the memory of the others. This pattern occurs in in-memory databases, game entity systems and analysis of large datasets.

```fa
type Human = { name: String, age: Integer }

mutable humans: Columnar<Human> = []

humans.add({ name = "John", age = 20 })
humans.add({ name = "Jane", age = 21 })
humans.add({ name = "Lea", age = 22 })

mutable total = 0
for { age } in humans {
	total += age
}
```

This loop reads the ages and never touches the names. Selecting the fields in the header is not required. A loop over whole elements reads only the fields that its body uses:

```fa
for human in humans {
	human.age += 1
}
```

The elements of a columnar are objects of one type. Numbers, texts, tuples, optional values and unions have no fields to store apart (`CL021`):

```fa
let ages: Columnar<Integer> = [] -- error: CL021
```

## References

Like a [`Pool`](/collections/pools), a `Columnar` gives stable references to its elements. Bind the reference returned by `add` with `use`. A `let` binding copies the element.

```fa
use john = humans.add({ name = "John", age = 30 })

humans.add({ name = "Jane", age = 28 }) -- does not move `john`

john.age += 1
```

A reference designates fields spread across several columns. This is invisible in your code: you can read them, change them, and give the element to any function that takes a `Human`.

`delete` takes a reference, and declares `invalidates element`. As in a [pool](/collections/pools#removing), it invalidates the references that may designate the deleted element, and only them. `deleteWhere` and `clear` declare `mutates self`. Every local reference into the columnar must be declared again before it is used.

| Operation | Effect |
| --- | --- |
| `add` | `mutates self.size` and returns a fresh reference to its element. With [several elements](/collections/pools) it returns nothing |
| `delete(element)`, `take(element)` | `invalidates element` |
| `deleteWhere`, `clear` | `mutates self` |
| `reserve(additional)` | `mutates self.capacity` |

```fa
use lea = humans.add({ name = "Lea", age = 28 })
use tom = humans.add({ name = "Tom", age = 35 })

humans.delete(lea)
console.log(tom.name) -- tom is another element
console.log(lea.name) -- error: REF001, deletion invalidated lea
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

A columnar is a [pool](/collections/pools#how-it-works) whose pages are split by field. A page has a fixed number of slots, and one run of memory per field: every `name`, then every `age`. An element has the same slot in every column.

- `add` takes the slot that was freed last, and otherwise appends after the last one. It writes each field into its column.
- `delete` marks the slot as free, once for all the columns. Nothing moves.
- `for { age } in humans` reads only the `age` runs, page after page, and skips the free slots.
- Copying, printing or comparing an element reads each of its columns. So does a function that receives the element through a function value.

A page reserves about 64 KB of addresses. A columnar of one object already uses 4 KB of memory for each field, so a program that needs thousands of small collections should keep them in pools or in arrays.

Only the native target has columns. In JavaScript, a columnar is a pool of objects: the same program gives the same result, at the speed of a pool.

A [`GrowingColumnar`](/collections/growing-collections) has the same pages and never has a free slot.

## Choosing between an array and a columnar

| | `Array<Human>` | `Columnar<Human>` |
| --- | --- | --- |
| Read one field over many objects | slower | fast |
| Read every field of the objects | fast | fast in a loop, slower to copy or print the objects |
| Append | fast | fast |
| Remove | shifts the array | constant time |
| References survive growth | no | yes |
| Order and indices | yes | no |
| Memory of a small collection | its elements | at least 4 KB for each field |

Start with an array. Move to a columnar when you have measured a loop that touches a small part of a large number of objects.

## Resources

- [Andrew Kelley: Practical Data Oriented Design](https://www.youtube.com/watch?v=IroPQ150F6c), by the creator of Zig, explaining the idea and its performance impact.

:::implementation
## Implementation details

The checker, the interpreter and JavaScript treat a columnar as a [pool](../../design/pools.md). Only [native code](../../design/native-code.md#columnars) gives it columns, and keeps whole objects in two cases:

- **A type of object that a function value can use after its call.** This is the case of a function type that takes a `Human` and is `async`, gives a `Task`, or whose parameter a `watch` block reads later. Every `Columnar<Human>` of the program then has the layout of a pool.
- **A type that contains itself**, such as `type Tree = { children: Array<Tree> }`.

With 1,048,576 objects of 64 bytes, a loop that adds one integer field took 0.55 ms in a columnar and about 3.2 ms in an array or a pool, on 31 December 2026.
:::
