---
status: backlog
priority: Non classée
milestone: beta
area: Types
tags:
  - checks
  - types
---

# Implement enumeration parsing

The documented  `Color.parse(text)` API currently gets E-OBJ-5 in the analyzer; implement it with its documented ParseError behavior. Ordinary enum-to-integer lowering, including pinned values and per-unit/generic/async calls, is implemented on LLVM targets.
