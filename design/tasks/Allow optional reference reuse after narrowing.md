---
status: backlog
priority: Non classée
area: References
tags:
  - types
  - patterns
  - checks
  - references
---

# Allow optional reference reuse after narrowing

**`reuse` of an optional reference from a narrowed one is refused.**
`mutable use other = values[0]` on `Array<Integer?>`, then `if slot is not none { reuse other = slot }` gives `REF006` ("`other` is an `Integer?`: it can't designate an `Integer`"), on the trunk too: `reuse` compares the narrowed type of `slot` with the declared type of `other` exactly. Expected: accepted, printing `[1, 5] [5, 2]` ([program](../reviews/repros/absent-reference-write/p06-bound-in-narrowed-branch.fa)).

[3. Completeness](../todo.md#3.%20Completeness)
