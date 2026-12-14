---
status: backlog
priority: Non classée
area: Performance
tags:
  - checks
  - ownership
  - performance
ids:
- O35
---

# Measure analyzer pass reduction

**O35 — Measured pass reduction.**
Reimplement only F→P optimization differences: shared scan parents, read/reference reuse, lazy region facts; preserve latest semantic code/closed facts. ([§3.4, slice 35](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: all preceding ownership sections; deterministic diagnostics and unchanged semantic behavior. Measure after the semantic work stabilizes. Wait for the owner before starting.

[Ownership plan and sources](../todo.md#Ownership%20and%20callable%20implementation%20work)
