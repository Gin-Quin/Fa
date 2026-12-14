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
