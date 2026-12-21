---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, unions, patterns]
ids: []
---

# Check literal members and pattern bindings

## Acceptance

Exercise literal members of a named union and duplicate literals. Check simple pattern bindings, leaving destructuring to level 2.

## Result

`21a0c94d5` · `202ce4637` · `0f99f849a` · `b4a50b860` · `c9009fb60`

A literal member of a [named union](../checker.md#523-named-unions) prints its data and keeps its identity. An error keeps its qualified name. A simple binding after `as` retains the type and interval of the matched alternatives.
