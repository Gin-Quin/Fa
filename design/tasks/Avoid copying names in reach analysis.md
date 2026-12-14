---
status: backlog
priority: Non classée
milestone: next
area: Performance
tags:
  - ownership
  - checks
  - performance
---

# Avoid copying names in reach analysis

**Minor: `reach_component` copies the names it is given (`symbols.to_vec()`) instead of borrowing them** (closure-escape task 1c review, round 2).
