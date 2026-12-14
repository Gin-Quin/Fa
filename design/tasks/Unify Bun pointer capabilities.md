---
status: backlog
priority: Non classée
area: Ownership
tags:
  - javascript
  - concurrency
  - ownership
ids:
- O19
---

# Unify Bun pointer capabilities

**O19 — Unified Bun pointer capabilities.**
Reimplement G layout_descriptor/foreign operations using final TypeInfo and AOT copy/drop; retain names.rs sanitization and exact parameter identities. ([§3.4, slice 19](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: foreign-code §Pointers / §Implementation details; memory-management §Explicit copy / §Unique values. Triage of G (2026-12-03) adds, each its own task: `Pointer`/`CArray` pairs in `types/subst.rs::unify_in` (G's `pointer-generic` fixture gives GN015/E-TYPE-1 on `main`); places and effects through `pointer.value` (G's `pointer-references.foreign.fa`: six REF004 and one EFF008 on `main`); G's `pointer-tasks.foreign.fa` rewritten with approved synchronization (REF013 today, rightly).

[Ownership plan and sources](../todo.md#Ownership%20and%20callable%20implementation%20work)
