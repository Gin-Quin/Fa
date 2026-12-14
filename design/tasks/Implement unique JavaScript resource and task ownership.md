---
status: backlog
priority: Non classée
area: Ownership
tags:
  - javascript
  - concurrency
  - ownership
ids:
- O12
---

# Implement unique JavaScript resource and task ownership

**O12 — Unique Resource/Task ownership on JS.** Reimplement borrowed Resource parameters, owning sinks, replacement/default temporaries and Task consumption using 5/9/10. ([§3.4, slice 12](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: memory-management §Unique values / §Parameters are references / §Lifetimes and destruction; foreign-code §Releasing C resources.

[Ownership plan and sources](../todo.md#Ownership%20and%20callable%20implementation%20work)
