---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, collections, checks, tests]
depends-on: ["[[Check generic item copies in collection operations]]"]
---

# Check generic copies of retained spread fields and items

Both package analysis paths on `a2895d6a0` miss `MEM003` at the task call in [a spread copying an entire field](../reviews/repros/alpha-workers/ownership/generic-spread.fa). A pool alternative does not discharge the requirement on the item. [The same kind of field discarded by projection](../reviews/repros/alpha-workers/ownership/generic-spread-project.fa) must remain valid. Bun, Node and native O0 and O3 print `42`. Collecting every parameter of the source at `ed79f5d89` incorrectly rejects the projection.

Match the winning public data fields and retained items to the destination after substitution. Cover object, collection and variadic spreads, replaced fields with surviving siblings, private fields, borrowed items and a transformed iterator. Keep evaluation of replaced inputs, independent move checks and earlier refusals.
