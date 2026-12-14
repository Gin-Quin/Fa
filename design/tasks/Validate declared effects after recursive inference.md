---
status: todo
priority: P5
area: Effects
tags:
  - checks
  - calls
  - types
  - effects
  - recursion
---

# Validate declared effects after recursive inference

**A declared effect is a false `EFF011` when the function calls a member of its cycle that finished with partial effects.**
`uncovered` is set only for a call into a function still walked; `f2` calling `f1`, walked earlier in the cycle and finished before the cycle's effects were known, reports its true `mutates m1` unused (`design/reviews/repros/cycle-effects/review-1/c1-stale-callee.fa`, `design/reviews/repros/cycle-effects/review-1/c2-random-seed-193.fa`; about 3% of the reviewer's random cycles, all refused on the base too). Never an unsound acceptance.

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
