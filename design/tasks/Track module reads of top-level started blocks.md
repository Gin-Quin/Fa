---
status: backlog
priority: Non classée
milestone: beta
area: Ownership
tags:
  - concurrency
  - ownership
---

# Track module reads of top-level started blocks

**A block the top-level code starts does not track the module values it reads (E3e, 2026-12-02).**
`task_reads` takes the block's captures, and a module value is not one, so the flow can't say when such a block stops reading it: E3e pins the value for good, and `start do { moduleTasks.length }`, `await`, then `let moved = moduleTasks` is refused (`MEM002`, conservative; `design/reviews/repros/moved-owner-still-read/m3.fa`). Inside a function the awaited twin is accepted.
