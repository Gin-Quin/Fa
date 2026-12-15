---
status: blocked
priority: P1
milestone: alpha
area: Types
tags: [types, references, effects, returns, incremental]
depends-on: ["[[Check writes through narrower structural references]]"]
---

# Preserve write restrictions on returned references

[Return an element through a readonly reference](../reviews/repros/alpha-projections/returned-restriction.fa). Both checks at `8cf0cddbc` accept the subsequent call. Require `STR007` at the write. Returning the element directly keeps the same owner and path and permits the write, printing 12.

Preserve restrictions on each possible result through a projection, a wrapper, an omitted dependent argument and an import. Keep reads valid. Check a caller-supplied argument separately from its default. Repeat after changing only the body to return the direct element, then undo the change.
