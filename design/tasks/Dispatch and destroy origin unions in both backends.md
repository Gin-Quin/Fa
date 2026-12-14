---
status: backlog
priority: Non classée
area: Ownership
tags:
  - unions
  - codegen
  - ownership
ids:
- O34b
---

# Dispatch and destroy origin unions in both backends

**O34b — Origin union dispatch/destruction in both backends.**
Runtime common-method tag/dispatch and actual written alternative through copy/move/erase, sharing native layouts only when semantically sound. ([§3.4, slice 34b](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: unions §Written alternatives with identical fields; foreign-code §Releasing C resources; memory-management §Lifetimes and destruction.

[Ownership plan and sources](../todo.md#Ownership%20and%20callable%20implementation%20work)
