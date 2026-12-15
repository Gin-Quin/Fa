---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, arrays, collections, ownership, tests]
---

# Copy ordinary items in JavaScript array spreads

[Spread an array of points](../reviews/repros/alpha-replacement/spread.fa) and increment the new items. Both package checks on `a5756760d` accept it. Bun, Node and web builds print 43 in both arrays. Directly constructing the array with `[items[0]]` prints 42 in the source and 43 in the result. Require the same independence when a spread supplies the items, including in an object field, an array passed to `push` and an array stored in a map.

Apply [the item rule](../../documentation/collections/arrays.md#construction-with-structure-items) at construction. Preserve evaluation order, existing explicit copies and moves, and refusals for unique items. Keep a [spread alongside a running task](../reviews/repros/alpha-replacement/spread-parent.fa) independent when assigning the parent through a reference. That case already prints 42 in the source, 43 in the destination and 42 from the task. [Native support](Compile%20array%20spreads%20on%20native.md) has a separate build failure.
