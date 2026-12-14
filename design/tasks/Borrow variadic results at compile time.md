---
status: backlog
priority: Non classée
area: Calls
tags:
  - ownership
  - interpreter
  - codegen
  - calls
---

# Borrow variadic results at compile time

**At compile time, a result borrowed from a variadic `mutates` parameter itself stops the evaluation.**
`firstOf = (...values: Counter): Counter in values throws IndexError mutates values`, which bumps each item and returns `try values[0]`, then `let chosen = try firstOf(first)`: Bun and native print `2 2`. The static stops with `META005` ("`none` can't be indexed"): `chosen` designates the caller's temporary array, which the write-back empties (`changed_items`, `comptime/lower.rs`). On the base it gave `2 1` silently. An exact fix needs the array's items to designate their places; at least the message should say what is unsupported. `design/reviews/repros/variadic-mutates-leftovers/review-2/result-in-values.fa`. The form that fixes it (cleanup audit 2026-12-10c, question 1, confirmed by the audits of 2026-12-11): the write-back done by the machine where the callee's frame is popped (an `Arg` whose items are evaluated as places), which removes `changed_items` and `written_back` of `comptime/lower.rs` (about +60 −100, read from the machine's code, not written): take it with this entry, with a net negative limit. Not items borrowed in the array: a `Reference` is never an owned value (`interpreter/src/references.rs`), and every reader of an array's items would have to follow it.

[Writable views and variadics](../todo.md#Writable%20views%20and%20variadics)
