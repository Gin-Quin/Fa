---
status: blocked
priority: P1
milestone: alpha
area: Ownership
tags:
  - native
  - collections
  - types
  - ownership
---

# Preserve borrowed optional lookup owners

**Preserve the owner of a borrowed optional lookup passed to a function.**
In [borrowed-argument.foreign.fa](../reviews/repros/safety5-nested/borrowed-argument.foreign.fa), native prints `drop 10` before `end` and again when the array goes out of scope. Bun releases it once after `end`. The argument of `read` borrows the element.

Review on 2026-12-14 found that treating every such argument as a borrow makes [a later mutation](../reviews/repros/alpha-borrowed/held.foreign.fa) unsafe. The current native compiler prints `3`. With the proposed lowering, deleting the owner in the second argument invalidates the first argument before the call. Check the analyzer’s held operand rule before relying on that borrow. Paused for architecture.

The same double destruction occurs after [borrowing the result of a pool insertion](../reviews/repros/alpha-borrowed/added.foreign.fa). On `1a904fba1` native prints `drop 30` before and after `end`. Bun and the plain native call print it only after `end`. Follow the return contract for every borrowed collection result, including insertion. See [moves from these references](Reject%20moves%20from%20optional%20collection%20references.md).
