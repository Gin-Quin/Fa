---
status: backlog
priority: Non classée
milestone: beta
area: Analyzer
tags:
  - calls
  - checks
  - types
  - analyzer
---

# Always evaluate optional call receivers

**The receiver of a `?.` call is checked as if it may not run (minor, false refusal; found by the review of task-false-refusals, 2026-12-06).**
`stopAndFind(task)?.run(0)`, where `stopAndFind` only cancels its task: the receiver always runs, but `BodyCx::optional_arguments` is raised around the whole `check_runtime_call` (callee included), so the task isn't ended and the next write gets `REF013` (the base refuses it too). Raise it only around the arguments. Program: `design/reviews/repros/task-false-refusals/review-2b/optional-receiver.fa`.
