---
status: backlog
priority: Non classée
milestone: beta
area: Generics
tags:
  - ownership
  - interpreter
  - generics
---

# Apply copy decisions in the interpreter

**The interpreter takes no copy decision (E3g, 2026-11-26).** It reads neither `lower::copies::Transfer` nor `NodeFlags::MOVE`: values are copied by its own representation. Say how compile-time evaluation agrees with the engines on copies, or read the analyzer's decisions.
