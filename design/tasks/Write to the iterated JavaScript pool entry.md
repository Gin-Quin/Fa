---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, collections, ownership, references, unions, tasks, tests]
depends-on: ["[[Transfer selected union values into JavaScript collections]]"]
---

# Write to the iterated JavaScript pool entry

[Replace the integer in a pool with a record holding a running task](../reviews/repros/alpha-replacement/loop-transfer.fa). On `a5756760d`, a JavaScript loop attempts to set the `task` property on the integer 0 and exits with an error. Native O0 and O3 print 42. Require 42 once and a clean exit, including when a conditional selects the replacement.

Assign to the [live slot](../../documentation/collections/pools.md#stable-references) in the pool evaluated on entry. Test forward and reverse traversal with gaps and repeated equal items. Rebinding the variable that supplied the pool must leave the loop attached to the original. Changes through another reference into that same pool must be visible. Check a scalar, an ordinary record and a change of union member. Verify the [read-only reference boundaries](Use%20live%20JavaScript%20pool%20entries%20at%20reference%20boundaries.md) separately.
