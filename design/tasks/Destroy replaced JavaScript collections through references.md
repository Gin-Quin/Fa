---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, javascript, collections, assignments, references, tests]
---

# Destroy replaced JavaScript collections through references

Replace a [pool](../reviews/repros/alpha-replacement/pool-replace.foreign.fa) or a [map](../reviews/repros/alpha-replacement/map-replace.foreign.fa) of resources through a reference to the destination. On `723e1a46f` the Bun, Node and web builds omit `drop 40`. Native O0 and O3 print `drop 40`, the new collection containing 42 and `drop 42`. Direct assignment prints all three on every target. A growing pool has the same discrepancy. Replacing an array, a resource or a record containing a resource through a reference already works.

Preserve [the owner at this location](../../documentation/advanced/memory-management.md#lifetimes-and-destruction). After obtaining the new value successfully, release the replaced contents once. The replacement remains live until its own last use. Verify an empty destination, an alias of the whole collection, a moved source and an exit during preparation. This example has neither a [branch in the right-hand side](Destroy%20replaced%20JavaScript%20values%20after%20evaluating%20branches.md) nor a captured environment.
