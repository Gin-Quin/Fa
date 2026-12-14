---
status: backlog
priority: Non classée
area: Unions
tags:
  - javascript
  - types
  - checks
  - unions
---

# Check integer ranges inside unions on Bun

**On Bun, `is` of an integer range on a union ignores the range.** `25` in `Integer<min = 0, max = 10> | Integer<min = 20, max = 30> | String`: Bun `is Integer<min = 0, max = 10>` true, native false (correct) (`design/reviews/repros/native-union-member/p4-ints.fa`, last line).

[Unions and patterns](../todo.md#Unions%20and%20patterns)
