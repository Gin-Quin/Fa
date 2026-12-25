---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, arrays, collections]
ids: []
depends-on:
  - "[[Look up sets and maps natively]]"
---

# Store growing arrays natively

A [growing array](../../documentation/collections/growing-collections.md) never moves an item, so a reference survives a `push`. An [inline array](../../documentation/collections/inline-arrays.md) makes the same promise within its capacity. An ordinary native array breaks both, since its `push` can move every item.

## Scope

- The [storage of an array](../intermediate-representation.md#23-types) in the IR, with stores from one to another
- [Segments](../native-code.md#growing-arrays) that stay in place, as [decided](../decisions.md#growingarray-keeps-stable-segments)
- An inline array that has room for its capacity from its first item
- Index steps, views, slices, copies, release, equality, hashes and printing
- The same JavaScript as before

An inline array keeps its items in a block of their own. Storage inside the owner is a later optimization behind the same type.

## Acceptance

[References to the items of growing and inline arrays](../../conformance/level-3/references/growing-items.fa) run natively.
