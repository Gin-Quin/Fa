---
status: todo
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, collections]
ids: []
---

# Look up sets and maps natively

Store [sets and maps](../native-code.md#sets-and-maps) as entries that never move, in insertion order, with an index of hashes.

## Scope

- Hash and equality of every key type, under structural SameValueZero
- `key_index`, `table_put` and `table_take`
- Copy, release, equality and printing
