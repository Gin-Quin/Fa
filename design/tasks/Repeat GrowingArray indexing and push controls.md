---
status: backlog
priority: Non classée
area: Performance
tags:
  - collections
  - performance
---

# Repeat GrowingArray indexing and push controls

**GrowingArray.** Repeat the indexing and push controls in `2026-11-16-arrays-growing.json` and the growing bytes comparison against Array. Instruction improvements alone do not establish CPU gains. Investigate hoisting indexed receivers from loop bodies while preserving bounds and stable addresses.

[4. Performance](../todo.md#4.%20Performance)
