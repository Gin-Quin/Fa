---
status: backlog
priority: P3
milestone: next
area: Language
tags: [language, collections, ownership]
ids: []
depends-on: []
---

# Exchange two items of an array without a copy

No code can exchange two items of an array when they are structures, because reading one borrows it:

```fa
type Job = { name: String, steps: Array<String> = [] }

mutable jobs: Array<Job> = [{ name = "a" }, { name = "b" }]
let first = jobs[0] -- error: MEM004
jobs[0] = jobs[1] -- error: MEM004
jobs[1] = first
```

With `copy`, each exchange duplicates the steps, and an array of resources is refused (`MEM003`). `take` and `insert` move the items, but also all those that follow. So a binary heap, a shuffle or a partition can't be written for every type. The [queue of the library](../../packages/std/library/collections/PriorityQueue.fa) uses a tree of arrays instead, where `push` and `pop` move the items.

## To decide

One candidate is a method `items.swap(first, second)`, which throws `IndexError` for an index that isn't proven, like `items[index]`. Every engine already has the operation, for [the sort with a comparator](../../packages/checker/src/array_methods/order.rs). It invalidates the references into the two items.

Another is `items.replace(index, item)`, which gives the old item back. It is more general, but an exchange then needs a value to leave in the place meanwhile.

## Acceptance

- A shuffle of an array of resources compiles, and each of them is destroyed once.
