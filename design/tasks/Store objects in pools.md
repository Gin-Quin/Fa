---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-7, collections, relations]
ids: []
depends-on: ["[[Implement language level 6]]"]
---

# Store objects in pools

[Pools](../../documentation/collections/pools.md) and [relations](../../documentation/advanced/relations.md), with their growing forms.

1. **Done on 30 December 2026**: `Pool` and `GrowingPool`, on every engine, with the [design](../pools.md). The list of a component follows a `Pool` by element.
2. **Done on 30 December 2026**: relations and their reverse sides, on every engine, with the [design](../relations.md).
3. **Done on 30 December 2026**: [sides without a reverse side](../../documentation/advanced/relations.md#without-a-reverse-side), which replace the planned `link` fields and the width of their indices.

[Columnars](Store%20objects%20by%20column.md) have their own task.
