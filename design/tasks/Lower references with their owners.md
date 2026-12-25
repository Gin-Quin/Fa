---
status: done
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

## Result

A local reference keeps its owner and saves its indices once. A function returns the [path below an owner](../intermediate-representation.md#references-returned-by-a-function), and the caller resolves it against its own argument.

- [Indices are evaluated once](../../conformance/level-3/references/index-once.fa), including in a [method receiver](../../conformance/level-3/references/returned-generic.fa).
- Reads and writes agree through a [stored function](../../conformance/level-3/references/returned.fa), a [loop](../../conformance/level-3/references/reuse-loop.fa) and a [dependent parameter](../../conformance/level-3/references/dependent.fa).
- A closure that stays within the call [updates its captures](../../conformance/level-3/effects/capture.fa), and a [callback reads each change](../../conformance/level-3/effects/live-capture.fa). A write in an [escaping closure](../../packages/checker/tests/cases/effects/capture.fa) gives `REF021`.
