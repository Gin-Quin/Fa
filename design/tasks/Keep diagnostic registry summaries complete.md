---
status: backlog
priority: Non classée
milestone: release
area: Diagnostics
tags:
  - checks
  - diagnostics
---

# Keep diagnostic registry summaries complete

**Summaries of the diagnostic registry cut mid-sentence.**
About forty summaries of `packages/analyzer/src/diagnostics/codes/*.rs` are fragments the old extraction script cut from the briefs: `")"` (`E-OPT-6`, `W-NUM-2`), `"see the advanced brief"` (`DEP007`, `DEP008`, `FFI010`), `"unknown); without it, …"` (`CLI004`), `"elsewhere)"` (`FN029`). Nothing prints them today (the doc comments of the statics only): rewrite each from its documentation page when a tool shows them (hover, `fa explain`).

**The summary of `FFI009` (`packages/analyzer/src/diagnostics/codes/advanced.rs`) lists `CArray` without its condition.** Since that task a `CArray` is a C type only when its items own no storage; the summary is in tooling-leftovers' area during wave K: add "of items owning no storage" after it lands.
