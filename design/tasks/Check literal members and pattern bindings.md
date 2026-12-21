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

`82e8a126e` · `ff0f42d4a`

[String tests](../../conformance/level-1/literal-types/open-string-tests.fa) refine a value of type `String` to a literal or a set of literals. A branch can use the proof established on the right of a short circuit. [Numeric patterns](../../conformance/level-1/literal-types/numeric-patterns-through-unions.fa) preserve the bounds of an optional payload.
