---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-2, functions, arrays]
ids: []
depends-on: ["[[Store and call functions and closures]]"]
---

# Call functions from collection operations

## Acceptance

Use array callbacks on both engines. Cover argument order, captures, return values, fallible operations and a custom comparator.

## Result

`0cadcbbd2` · `3f67f63ff` · `7ec4a6741` · `a507ce295`

The [array examples](../../conformance/level-2/array-callbacks.fa) exercise argument order, captures, preconditions and early exits. [Comparator calls](../../conformance/level-2/sort-callbacks.fa) and [deletion on failure](../../conformance/level-2/delete-where.fa) use the same checked traversal and execution engines.
