---
status: backlog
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

The checker written in Fa searches the relations between the variables of a program in this order. It has [its own binary heap](../../compiler/packages/checker/library/chains.fa), about forty lines of index arithmetic. The one in Rust uses `BinaryHeap`.

One candidate is a `std.collections.PriorityQueue<Item>` with `add`, `takeFirst`, `first` and `size`, over an array, with the order of `sort` and an optional comparator. It is ordinary Fa code, so it needs nothing from the compiler.

## Acceptance

- The library and its page say what the order of two equal items is.
- The checker in Fa uses it, and a check takes the same time.
