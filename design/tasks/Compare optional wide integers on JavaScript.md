---
status: backlog
priority: Non classée
area: JavaScript
tags:
  - javascript
  - types
  - tests
  - generics
---

# Compare optional wide integers on JavaScript

**JavaScript optional wide-integer equality.**
The pre-scalar64 compiler (`574bcf21`) fails `let map: Map<Int64, Int64> = [(1, 11)]` followed by `assert map.get(1) == 11`, printing equal-looking 11 operands. Preserve numeric equality across the optional BigInt-backed Int64 and Integer representations; explicitly typed Int64 expectations already pass. Add the optional/narrow and unsigned cases to JS regression coverage. Also preserve wide literal representation inside generic integer constructors: `design/reviews/repros/collections-maps/js-generic-wide-literal/main.fa` instantiates a constant `Map<UInt32,V>` with `V = Int64` but stores a Number, so `held == Int64(7)` fails with equal-looking operands on Bun/Node/web. This predates the native map fixes; reproduce with `fa run <path>`.

[Test harness and performance](../todo.md#Test%20harness%20and%20performance)
