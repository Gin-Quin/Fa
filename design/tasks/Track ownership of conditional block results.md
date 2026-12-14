---
status: backlog
priority: Non classée
area: Ownership
tags:
  - checks
  - javascript
  - native
  - ownership
---

# Track ownership of conditional block results

**A block's local returned as a conditional's result is a place the conditional chooses, refused where the conditional is used as a value (`MEM003`; since conditional-remaining-forms, 2026-12-11).**
`for resource in xs.values().map(make).toArray() catch _error => { let fallback = [Resource { value = 7 }]; fallback } { … }` was accepted, and Bun destroyed `fallback` before the loop read it, native also a second time, while JavaScript leaked the `toArray` arm's array (found by the review of js-iterator-drops, round 3, 2026-12-06); it is now refused as the same handler given as an argument already was (`let resources = … catch _error => { …; fallback }` then `for resource in resources` runs correctly on Bun and native). Accepting it would need the block's last read of its own local to be a move (then not a place for `refuse_unique_copies`), and the engines to destroy it once from there: `lower::copies::is_temporary` counts a conditional as a temporary only when each of its results is one. Programs (refused): `design/reviews/repros/js-iterator-drops/review-3/owned-local-result.foreign.fa`, `owned-local-fallback.foreign.fa`, `design/reviews/repros/js-temporary-fact/engineer/c9.foreign.fa`.

[Moves, destruction and temporary values](../todo.md#Moves,%20destruction%20and%20temporary%20values)
