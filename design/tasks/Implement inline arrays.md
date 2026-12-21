---
status: blocked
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
