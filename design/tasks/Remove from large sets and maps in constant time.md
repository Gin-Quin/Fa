---
status: backlog
priority: P3
milestone: beta
area: Compiler
tags: [compiler, native, collections, performance]
ids: []
depends-on: ["[[Look up sets and maps natively]]"]
---

# Remove from large sets and maps in constant time

In native code, `delete` on a `Set` or a `Map` [lowers every position that follows](../native-code.md#sets-and-maps). 100,000 removals from one set of 100,000 items take 32 seconds, and 0.84 seconds on Bun. The [relations](../relations.md#lists-and-places) keep lists instead.

Mark the removed entry, and rebuild the entries and their index once half of them are marked. Iteration keeps the order of insertion and skips the marks. A growing set must keep the places of its items across a rebuild.
