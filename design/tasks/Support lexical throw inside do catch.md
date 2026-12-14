---
status: backlog
priority: Non classée
milestone: beta
area: Ownership
tags:
  - memory
  - ownership
ids:
- O36
---

# Support lexical throw inside do catch

**O36 — Lexical `throw` inside `do … catch` (from P).**
`documentation/values/errors.md` (direct throw caught lexically) is settled, but `main` refuses P's `lexical-throws.fa` with six errors and four warnings. Port the behavior of P's `check/errors.rs` onto today's flow joins: the program prints `9 7` / `11` / `13` / `true false` / `19`; a rethrow and an uncaught negative twin; the moved state joined after a failure; compile time and every engine (triage of P, task 3).

[Implementation order and acceptance criteria](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices) · [Ownership snapshots](../archive/README.md#ownership-snapshots)
