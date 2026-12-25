---
status: backlog
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, collections]
ids: []
depends-on:
  - "[[Store arrays and bytes natively]]"
  - "[[Compare and print every value natively]]"
---

# Look up sets and maps natively

Store sets and maps as entries in insertion order with an index of hashes.

## Scope

- Hash and equality of every key type, under structural SameValueZero
- `key_index`, `table_put` and `table_take`
- Copy, release, equality and printing
