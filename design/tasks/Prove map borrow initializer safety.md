---
status: backlog
priority: Non classée
area: Collections
tags:
  - references
  - ownership
  - collections
---

# Prove map borrow initializer safety

**Map borrow initializer proof.**
Scalar64 inline slots are available under the existing reference exclusions, but word-count numeric keys remain chunked: `short_reference` rejects `random.next` inside the reference-producing getOrInsert initializer. Separate effects evaluated before the returned reference exists from calls after it; retain escaping/callback/async and live-reference invalidation proofs consistently in whole-program and per-unit facts. Do not rewrite the benchmark to force eligibility.

[Test harness and performance](../todo.md#Test%20harness%20and%20performance)
