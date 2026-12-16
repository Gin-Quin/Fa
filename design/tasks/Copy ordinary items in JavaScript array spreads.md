---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, arrays, collections, ownership, tests]
depends-on: ["[[Check generic copies of retained spread fields and items]]"]
---

# Copy ordinary items in JavaScript array spreads

[Spread an array of points](../reviews/repros/alpha-replacement/spread.fa) and increment the new items. Both package checks on `a5756760d` accept it. Bun, Node and web builds print 43 in both arrays. Directly constructing the array with `[items[0]]` prints 42 in the source and 43 in the result. Require the same independence when a spread supplies the items, including in an object field, an array passed to `push` and an array stored in a map.

Apply [the item rule](../../documentation/collections/arrays.md#construction-with-structure-items) at construction. Preserve evaluation order, existing explicit copies and moves, and refusals for unique items. Keep a [spread alongside a running task](../reviews/repros/alpha-replacement/spread-parent.fa) independent when assigning the parent through a reference. That case already prints 42 in the source, 43 in the destination and 42 from the task. [Native support](Compile%20array%20spreads%20on%20native.md) has a separate build failure.

In a mixed literal such as `[...points, points[0]]`, make each stored point independent once. Test a literal that is one arm of a choice, including [a choice with a running task](Transfer%20selected%20union%20values%20into%20JavaScript%20collections.md). Copying the entire array after construction duplicates work on already independent elements. Check [which generic elements may be copied](Check%20generic%20copies%20of%20retained%20spread%20fields%20and%20items.md) before introducing new item copies.
