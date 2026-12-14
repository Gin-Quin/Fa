---
status: backlog
priority: Non classée
area: Tooling
tags:
  - native
  - strings
  - ownership
  - tooling
---

# Report implicit native string copies

**String copy visibility (tooling, lead 2026-11-16).** Add a `fa check` option reporting implicit native String copies with source sites and reasons (mutable destination, escaping lifetime, source modification). Satisfy memory-management §Strings and strings §Implementation details; no change to ordinary String semantics.

[Ownership and callable implementation work](../todo.md#Ownership%20and%20callable%20implementation%20work)
