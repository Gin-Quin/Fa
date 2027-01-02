---
status: done
priority: P4
milestone: next
area: Library
tags: [library, collections, performance]
ids: []
depends-on: []
---

# Take the smallest value of a collection first

A search that visits the nearest value first, a scheduler or a merge of several lists all need a collection that gives its smallest value and receives others in between. `std` has none. The two ways that a program has today cost the whole list at each step:

- sort the array again after each addition;
- insert at the right position, which moves every item after it.

The checker written in Fa searches the relations between the variables of a program in this order. It had [its own binary heap](../../compiler/packages/checker/library/chains.fa), about forty lines of index arithmetic. The one in Rust uses `BinaryHeap`.

## What was done

[`std.collections.PriorityQueue<Item>`](../../documentation/collections/priority-queues.md) has `add`, `takeFirst`, `first` and `size`, with the order of `sort` and a comparator for the items that have no order of their own. It is [ordinary Fa code](../../packages/std/library/collections/PriorityQueue.fa).

It is a pairing heap, not a binary one. A binary heap exchanges the items of an array, which [no code can do without copying them](<Exchange two items of an array without a copy.md>). In a pairing heap, every move is a `push` or a `pop`, so an item is never copied and can be a resource. Adding an item takes one comparison, so a queue needs no other way to start from a list. Each item also has the number of its arrival, which a comparison only reads for equal items. So they leave in the order of their arrival, and the order does not depend on the shape of the tree.

The checker in Fa now uses it. Exact instructions of a check, by the compiler in Fa:

| Check of | Own heap | Queue |
| --- | --- | --- |
| `packages/operations/library/fields.fa` | 513.6 M | 513.3 M |
| the package `parser`, with 67,844 searches | 20,106 M | 20,115 M |
| a program written for this, with 60 values between two others | 145.3 M | 158.9 M |

The queue alone costs about half as much again as the heap: a tree allocates a list for the items under it, and the heap copied steps that own no storage. But the searches are 0.4 % of the check of `parser`. The order of equal steps matters more: with the order of arrival, the third program visited 28 % more values and took 192.8 M. So the comparator also compares the values, as before.

Writing it met three other limits of the language, each with its note: [[Return a reference into a collection of an item]], [[Accept any number as the result of a stored comparator]] and [[Take an argument at its last use]].

## Acceptance

- [x] The library and its page say what the order of two equal items is.
- [x] The checker in Fa uses it, and a check takes the same time.
