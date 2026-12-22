---
status: blocked
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-3, references, lowering, ir]
ids: []
depends-on:
  - "[[Resolve places and borrowed references]]"
  - "[[Represent ownership and cleanup in the IR]]"
---

# Lower references with their owners

## Acceptance

- Lower the owner path checked for a parameter, an element, a method receiver or a returned reference. Evaluate the owner and each index once in source order.
- Run reads and writes through aliases on both engines. Compare owner identity across a call, a loop and a [stored function](../decisions.md#reference-results-carry-their-owner-contract).
- Allow a [closure](../../documentation/functions/defining-functions.md#closures) that stays within the call to update a captured mutable local. An escaping closure keeps its own copy of the value. Reject writes to that copy.
