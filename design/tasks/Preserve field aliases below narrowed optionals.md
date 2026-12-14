---
status: backlog
priority: Non classée
area: Effects
tags:
  - types
  - references
  - patterns
  - effects
---

# Preserve field aliases below narrowed optionals

**A direct write below an optional narrowed by a test invalidates a field alias that crosses no owning edge (pre-existing; found by the reviewer of `narrowed-optional-reference`, 2026-12-09).**
Inside `if holder.inner != none`, `use text = holder.inner.first.text` then `holder.inner.first = Lists { … }`: `REF001`, while the twin without the optional is accepted. `place_type` returns no type below an optional narrowed by a test (no payload step), so `mutation_invalidates` answers "invalidated". A false refusal. Program: `design/reviews/repros/narrowed-optional-reference/review-5/i01-direct-write-below-narrowed.fa`.

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)
