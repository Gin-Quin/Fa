---
status: backlog
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, arrays, collections]
ids: []
depends-on:
  - "[[Look up sets and maps natively]]"
---

# Store growing arrays natively

A [growing array](../../documentation/collections/growing-collections.md) never moves an item, so a reference survives a `push`. The IR lowers it to an ordinary array, whose native `push` can move every item.

An [inline array](../../documentation/collections/inline-arrays.md) makes the same promise within its capacity and has the same problem.

## Scope

- A type of the IR that distinguishes growing arrays, with its stores from and to ordinary arrays
- [Segments](../decisions.md#growingarray-keeps-stable-segments) that stay in place, as decided
- An inline array that has room for its capacity from the start
- Index steps, slices, copies, release, equality and printing
- The same JavaScript as today

## Acceptance

[References to the items of a growing array](../../conformance/level-3/references/growing-items.fa) run natively, without the comment that limits the program to Bun.
