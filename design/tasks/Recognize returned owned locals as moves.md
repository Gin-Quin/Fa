---
status: backlog
priority: Non classée
area: Ownership
tags:
  - memory
  - ownership
---

# Recognize returned owned locals as moves

**A returned local the function owns is a move the liveness does not grant (E2, 2026-11-25).**
The JavaScript generator's `copy_returned` (`codegen-js/src/generate/objects.rs`) returns a `mutable` local, or a `let` of a fresh value, without a copy by its own rule (`is_owned_local`), after `lower::copies::transfer` answered `Copy`. The analyzer should flag that read `NodeFlags::MOVE` (owner `check/moves/graph.rs`, with E3's list of moves the liveness should grant), so that `transfer` answers `Move` and `is_owned_local` leaves.

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
