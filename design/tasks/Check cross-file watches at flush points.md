---
status: backlog
priority: Non classée
area: References
tags:
  - reactivity
  - checks
  - references
---

# Check cross-file watches at flush points

**A reference across a flush point, through another file's `watch` blocks (follow-up of `references-flush-watch`, 2026-12-09).**
A flush point invalidates what the effects of the file's own `watch` blocks reach (`finish_flushed_references`). A file holds no reference into another file's private value (`REF004`), so two doors remain: (a) an `export mutable` value, which another file's block may write: a conditional whose place is below one should always be reported; (b) the file's own export called by another file's block: the effects of that function on module-level values should join `watch_effects`. Not probed end to end: write the two packages first; if neither runs wrong, record why and close (`fa-lead/reports/architect-watch-write-sets.md`, "Follow-up 1").

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)
