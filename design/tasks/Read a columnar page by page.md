---
status: backlog
priority: P4
milestone: next
area: Compiler
tags: [compiler, native, performance, collections]
ids: []
depends-on: ["[[Store objects by column]]"]
---

# Read a columnar page by page

A loop over a [columnar](../native-code.md#columnars) finds the page of each element again, and asks whether each slot is free. LLVM therefore computes one element at a time.

Two nested loops, one over the pages and one over the slots of a page, would let it compute several elements at once. In a prototype in C, one field was read 2 to 3.5 times faster than today.

- The address of the page and the end of its slots are computed once for each page. The body can add elements, so the end can only be read once when nothing in the body changes the collection.
- A page without a free slot needs no test. The runtime can count the free slots of each page.
- `break`, `continue` and the errors of the body leave both loops.

Measure with the loops of the [design](../native-code.md#columnars), then check that a loop over a pool loses nothing.
