---
status: backlog
priority: Non classée
area: Diagnostics
tags:
  - checks
  - diagnostics
---

# Keep diagnostic registry summaries complete

**Summaries of the diagnostic registry cut mid-sentence.**
About forty summaries of `packages/analyzer/src/diagnostics/codes/*.rs` are fragments the old extraction script cut from the briefs: `")"` (`E-OPT-6`, `W-NUM-2`), `"see the advanced brief"` (`DEP007`, `DEP008`, `FFI010`), `"unknown); without it, …"` (`CLI004`), `"elsewhere)"` (`FN029`). Nothing prints them today (the doc comments of the statics only): rewrite each from its documentation page when a tool shows them (hover, `fa explain`).

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
