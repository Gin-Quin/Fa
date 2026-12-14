---
status: backlog
priority: Non classée
area: References
tags:
  - types
  - checks
  - closures
  - references
---

# Ignore writes in unevaluated type operands

**A call in an unevaluated `Type<…>` operand still writes the escaping closure's copy (`REF021`, a false refusal; found at the merge of main into E11, 2026-12-03).**
`let other: Type<bump()> = 3` in an escaping closure, `bump` a local function writing a captured `mutable` local or a captured reference: `REF021` at `bump()`, though nothing in the operand runs. Main refuses the `mutable` local alike: `apply_closure_effects` and `replay_reference_writes` don't read `BodyCx::unevaluated`, which only `note_cancelled` reads. Skip a closure's effects and replayed writes under `unevaluated`, as its cancels are. Programs: `design/reviews/repros/captured-reference-writes/merge/unevaluated.fa`, `design/reviews/repros/captured-reference-writes/merge/unevaluated-mutable.fa`.

[References held across operations](../todo.md#References%20held%20across%20operations)
