---
status: done
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, level-1, arrays, types, errors]
ids: ["24"]
depends-on: ["[[Check and lower array methods]]", "[[Iterate over arrays with for]]"]
---

# Implement inline arrays

Add [InlineArray](../../documentation/collections/inline-arrays.md) with a fixed capacity and an initialized prefix. Reuse array access, iteration and method rules where they agree.

## Acceptance

- Test zero capacity, exactly full and oversized literals. Only initialized items may be read. An inline array cannot reserve more space.
- Exercise proven room, certain overflow and an uncertain push. `CapacityError.InlineFull` leaves the contents unchanged.

## Result

`fbf03531e`

The [initialized prefix](../../conformance/level-1/inline-arrays/initialized-prefix.fa) shares array reads, writes and iteration. A [full list](../../conformance/level-1/inline-arrays/full.fa) rejects a push before publication. Item construction runs first. The IR needs storage only for initialized items.
