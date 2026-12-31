---
status: backlog
priority: P4
milestone: next
area: Compiler
tags: [compiler, collections, performance]
ids: []
depends-on: ["[[Store objects by column]]"]
---

# Keep ordered objects by column

[`OrderedColumnar`](../../documentation/collections/columnars.md#ordered-columnars) has the interface of an array and one array for each field. The name is refused today (`E-LEVEL-1`).

It moves its elements, so it can use neither the slots of a [pool](../pools.md) nor the pages of a [columnar](../native-code.md#columnars), whose addresses contain the slot. A reference to an element would need the collection and an index. Look first for a program that needs both the order and the columns.
