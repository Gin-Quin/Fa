---
status: backlog
priority: Non classée
milestone: beta
area: Ownership
tags:
  - collections
  - ownership
---

# Transfer known unique tuple positions

**Transfer a known unique tuple position.** Both named and temporary tuples currently give `MEM002`. Before enabling the [specified move](../../documentation/advanced/memory-management.md#partial-field-moves), make the tuple drop its remaining items once and let the destination own the selected one. See the [indexed ownership case](../../packages/analyzer/tests/cases/references/temporary-index-unique.foreign.fa).
