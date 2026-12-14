---
status: backlog
priority: Non classée
area: Calls
tags:
  - ownership
  - closures
  - checks
  - calls
---

# Refine local callback reads after argument moves

**A function a call runs calling a local function that reads only a field next to the one an argument took, or reads the taken value only in a default its own call gives, is refused (a sound false refusal; js-destroy-replaced, 2026-12-06, kept by call-argument-captures).**
`function read = (): Integer => box.other` then `values.reduce((accumulator, item) => Resource { value = read() + accumulator.value + item }, box.resource)`, or `run(() => read(), holder.pair)` with `read` reading `holder.other`: `MEM002`, because `refuse_reads_after_taking` (`check/moves.rs`) knows what a called local function captures (`called_captures`: `box`), not which fields it reads nor where (the same for `function helper = (): Integer => pair.resource.value`, `function take = (given: Pair, offset: Integer = helper()) => …` called `take(pair, 10)`, and `run(() => take(10), pair)` with `take`'s default reading `pair`: `design/reviews/repros/call-argument-captures/review-2/default-indirect-helper.foreign.fa`, `design/reviews/repros/call-argument-captures/review-2/default-nested-overridden.foreign.fa`). Following the called functions' bodies needs every function a capture is reached through: `called_captures` keeps only the outermost one per capture, so walking it alone would miss an intermediate reader. Programs: `design/reviews/repros/js-destroy-replaced/review-7/sibling-indirect.foreign.fa`, the `siblingThroughCall` function of `design/reviews/repros/call-argument-captures/engineer/forms.foreign.fa`.

[Calls, callbacks and generic lifetimes](../todo.md#Calls,%20callbacks%20and%20generic%20lifetimes)
