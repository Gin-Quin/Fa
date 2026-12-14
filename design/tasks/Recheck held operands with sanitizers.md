---
status: backlog
priority: Non classée
area: References
tags:
  - ownership
  - native
  - concurrency
  - references
---

# Recheck held operands with sanitizers

**Operands a sanitizer run could let back in (operands-held-by-default, 2026-11-26).**
Two kinds of operand stay held for want of evidence that the native code reads live storage: a `String` read by an operator or an argument (`round2/concat-string.fa`, `equality-string.fa`: the same output on Bun and natively, but a freed string can still print right), and a whole variable a later operand replaces (`round2/equality-variable.fa`: `true` everywhere). With a sanitizer (or Valgrind) showing no read of freed memory natively, `String` joins `is_loaded` (option C of Fable's question 1, 2026-12-02: when the engines copy every ordinary value at a capture, `String` and flat records, `captures_reference` asks the ownership category instead of `is_loaded`; this also makes a `when … as` binding of a `String` a copy again: `when pending is { String as text => { pending = none; text } }`, refused since task 45, `references/when-binding-invalidated.fa`) and the replaced variable is a store; none of the census's refusals in the repository comes from either (three of the review's repros do). Measured by `mem004-record-fields` (2026-12-06): asking `ownership(ty) != Ordinary` alone in `captures_reference` drops 27 refusals in 19 tracked files (`MEM004` of pool-node and top-level captures: `review2-*-observe.fa`, `review2-transitive-closure-alias.fa`, `review-links-closure-*.fa`, `top-level-*-escape.fa`, the `design/reviews/repros/links-1a/` and `design/reviews/repros/links-1a-2/` programs; `CONC017` in `detached-task-reference-errors.fa` and `captured-reference-writes-errors.fa`): each needs the engines' copy proved (leak check, sanitizer) before it is let back in.

[References held across operations](../todo.md#References%20held%20across%20operations)
