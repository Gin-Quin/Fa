---
status: backlog
priority: Non classée
area: Calls
tags:
  - native
  - calls
---

# Convert variadic spread items consistently

**Spreads into variadic parameters.**
An array of wider objects: Bun stops in `copy$Lists`, native refuses the conversion (`design/reviews/repros/variadic-items-only/review-1/spread-wide.fa`). A generic callee with a variadic `Array<Item>` parameter is refused natively (`design/reviews/repros/variadic-items-only/review-1/generic-callee.fa`). A started call that changes spread items needs an existing `Array` with the same item layout. Extending this to other storage, including `GrowingArray`, requires writing back to the original elements.

[Writable views and variadics](../todo.md#Writable%20views%20and%20variadics)
