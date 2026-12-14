---
status: backlog
priority: Non classée
area: Unions
tags:
  - types
  - unions
---

# Review shared union member selection

**Union member selection.** Check whether `record_union_member` and `sink_union_member` can share a selection rule while preserving their different filters, especially ambiguous object members (`TY041`). See [the analyzer](../../packages/analyzer/src/check/mod.rs).

[Unions and patterns](../todo.md#Unions%20and%20patterns)
