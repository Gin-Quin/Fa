---
status: backlog
priority: Non classée
area: Ownership
tags:
  - types
  - concurrency
  - ownership
---

# Move unique values through conditional targets

**Take a value that can't be copied through a conditional target or an optional chain (engines; nobody asked).**
E3i refuses `(if flag { holder } else { … }).tasks` and `holder?.tasks` (`MEM002`, naming the direct form) because no engine gives a place up there: `moved_reads` is read at a name and at a chain of fields of a name only (JS `moving_read`/`field_moved_out`, LLVM's `Name` lowering and `is_place`). Accepting them is engine work: give the place up in the branch that designates it.

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
