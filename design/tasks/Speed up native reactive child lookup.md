---
status: backlog
priority: Non classée
area: Performance
tags:
  - native
  - reactivity
  - collections
  - performance
---

# Speed up native reactive child lookup

**Natively, the children of a reactive source are scanned linearly.**
`fa_source_child`: writing every element of a `state` array by index costs 0.13 s for 20,000 elements, 0.57 s for 40,000 (not reactive: 0.003 s; Bun 0.05 and 0.07 s); a loop writing every element through its variable costs the same since native-loop-element-source (100,000 elements of a `GrowingArray`, O3: 2.9 s and 12.5 MB through the variable, 2.8 s by index), and so does a lambda of the body capturing the variable, which makes its child each time it is made even when it only reads it (review 1 of native-loop-element-source: 100,000 lists, a reading lambda per round, one write: 1.78 s / 25.1 MB at O3, base 0.02 s, Bun 0.13 s; `design/reviews/repros/native-loop-element-source/lambda-reads.fa`); index the children past a few.

[Reactive reads and subscriptions](../todo.md#Reactive%20reads%20and%20subscriptions)
