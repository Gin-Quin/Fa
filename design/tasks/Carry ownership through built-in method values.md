---
status: backlog
priority: Non classée
area: Effects
tags:
  - calls
  - ownership
  - effects
---

# Carry ownership through built-in method values

**A built-in method read as a function value must carry what it owns (follow-up of A19, decided by Fable, 2026-12-11; pre-existing beside it).**
A built-in owns an argument it stores, returns or writes (`builtins::effects::owns_argument`, read from the call's record): the day `let add = items.push` runs on an engine (today `AN001` on JavaScript, not lowered natively), its function type must carry that fact, or the form must be refused for a parameter the built-in owns. Seen on the way: `let keep = kept.push; keep(first)` with a `let` resource is `EFF007` "`keep` mutates its argument" (the receiver's effect lands on the first argument, see [method value effects](Remap%20receiver%20effects%20for%20method%20values.md)); with `mutable first` it is accepted (`design/reviews/repros/architect-argument-owner-builtins/method-value.foreign.fa`).

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)
