---
status: backlog
priority: Non classée
area: Ownership
tags:
  - collections
  - ownership
---

# Transfer known unique tuple positions

**Transfer a known unique tuple position.** Both named and temporary tuples currently give `MEM002`. Before enabling the [specified move](../../documentation/advanced/memory-management.md#partial-field-moves), make the tuple drop its remaining items once and let the destination own the selected one. See the [indexed ownership case](../../packages/analyzer/tests/cases/references/temporary-index-unique.foreign.fa).

[Moves, destruction and temporary values](../todo.md#Moves,%20destruction%20and%20temporary%20values)
